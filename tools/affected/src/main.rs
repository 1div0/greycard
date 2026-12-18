//! Prints the cargo-nextest filterset a change between two commits
//! reaches: `all()`, `none()`, or the packages' tests.
//!
//! ```text
//! greycard-affected [--repo DIR] [--worktree DIR] [--cache DIR]
//!                   [--format filterset|json] BASE HEAD
//! ```
//!
//! Both package graphs are read with `cargo metadata` in one scratch
//! worktree (`--worktree`, default `target/affected-worktree`, made if
//! missing), checked out at each commit in turn: determinator compares
//! package ids, and a path package's id holds its directory, so the two
//! graphs must come from the same place. `--cache` keeps each commit's
//! metadata as JSON.

use std::{
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context, Result, bail};
use camino::Utf8Path;
use greycard_affected::select;
use guppy::graph::PackageGraph;

struct Args {
    repo: PathBuf,
    worktree: Option<PathBuf>,
    cache: Option<PathBuf>,
    format: String,
    base: String,
    head: String,
}

fn args() -> Result<Args> {
    let mut a = std::env::args().skip(1);
    let mut repo = PathBuf::from(".");
    let (mut worktree, mut cache, mut format) = (None, None, "filterset".to_string());
    let mut revs = Vec::new();
    while let Some(arg) = a.next() {
        match arg.as_str() {
            "--repo" => repo = a.next().context("--repo DIR")?.into(),
            "--worktree" => worktree = Some(a.next().context("--worktree DIR")?.into()),
            "--cache" => cache = Some(a.next().context("--cache DIR")?.into()),
            "--format" => format = a.next().context("--format KIND")?,
            s if s.starts_with('-') => bail!("unknown flag {s}"),
            _ => revs.push(arg),
        }
    }
    let [base, head]: [String; 2] = revs
        .try_into()
        .map_err(|_| anyhow::anyhow!("usage: greycard-affected [flags] BASE HEAD"))?;
    Ok(Args {
        repo,
        worktree,
        cache,
        format,
        base,
        head,
    })
}

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git").arg("-C").arg(dir).args(args).output()?;
    if !out.status.success() {
        bail!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    Ok(String::from_utf8(out.stdout)?)
}

/// `cargo metadata` for `rev`, run in `worktree` checked out there.
fn metadata(repo: &Path, worktree: &Path, cache: Option<&Path>, rev: &str) -> Result<String> {
    let sha = git(repo, &["rev-parse", &format!("{rev}^{{commit}}")])?
        .trim()
        .to_string();
    let cached = cache.map(|c| c.join(format!("{sha}.json")));
    if let Some(c) = &cached
        && let Ok(json) = std::fs::read_to_string(c)
    {
        return Ok(json);
    }
    if !worktree.join(".git").exists() {
        let path = worktree.to_string_lossy();
        git(repo, &["worktree", "add", "--detach", &path, &sha])?;
    } else {
        git(
            worktree,
            &["checkout", "--quiet", "--detach", "--force", &sha],
        )?;
    }
    let out = Command::new("cargo")
        .args(["metadata", "--format-version", "1"])
        .current_dir(worktree)
        .output()?;
    if !out.status.success() {
        bail!(
            "cargo metadata at {sha}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let json = String::from_utf8(out.stdout)?;
    if let Some(c) = &cached {
        std::fs::create_dir_all(c.parent().unwrap())?;
        std::fs::write(c, &json)?;
    }
    Ok(json)
}

fn main() -> Result<()> {
    let a = args()?;
    let repo = PathBuf::from(git(&a.repo, &["rev-parse", "--show-toplevel"])?.trim());
    let worktree = a
        .worktree
        .clone()
        .unwrap_or_else(|| repo.join("target/affected-worktree"));
    let worktree = std::path::absolute(worktree)?;
    let cache = a.cache.as_deref();
    let old = PackageGraph::from_json(metadata(&repo, &worktree, cache, &a.base)?)?;
    let new = PackageGraph::from_json(metadata(&repo, &worktree, cache, &a.head)?)?;

    let diff = git(
        &repo,
        &[
            "diff",
            "--name-only",
            "--no-renames",
            "-z",
            &a.base,
            &a.head,
        ],
    )?;
    let paths: Vec<&Utf8Path> = diff
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(Utf8Path::new)
        .collect();
    let s = select(&old, &new, &paths)?;

    match a.format.as_str() {
        "filterset" => println!("{}", s.filterset()),
        "json" => {
            let quoted = |v: &mut dyn Iterator<Item = &String>| {
                v.map(|p| format!("{p:?}")).collect::<Vec<_>>().join(",")
            };
            println!(
                "{{\"files\":{},\"all\":{},\"ui\":{},\"packages\":[{}],\"reasons\":[{}],\"filterset\":{:?}}}",
                paths.len(),
                s.all,
                s.packages.contains("greycard-ui"),
                quoted(&mut s.packages.iter()),
                quoted(&mut s.reasons.iter()),
                s.filterset(),
            );
        }
        f => bail!("unknown format {f}"),
    }
    Ok(())
}
