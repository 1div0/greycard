//! The rules against the tree they are for: every tracked file is
//! matched to a package or a rule, and a file a crate reads from
//! outside its own folder reaches that crate. A new folder, or a test
//! that starts reading a file elsewhere, fails here until rules.toml
//! says what it reaches.

use std::{
    collections::BTreeSet,
    path::{Component, Path, PathBuf},
    process::Command,
    sync::OnceLock,
};

use camino::Utf8Path;
use determinator::{Determinator, rules::PathMatch};
use greycard_affected::{SCANNING_TESTS, rules, select};
use guppy::{MetadataCommand, graph::PackageGraph};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn graph() -> &'static PackageGraph {
    static GRAPH: OnceLock<PackageGraph> = OnceLock::new();
    GRAPH.get_or_init(|| {
        MetadataCommand::new()
            .current_dir(root())
            .build_graph()
            .expect("cargo metadata on the workspace")
    })
}

fn tracked() -> &'static Vec<String> {
    static FILES: OnceLock<Vec<String>> = OnceLock::new();
    FILES.get_or_init(|| {
        let out = Command::new("git")
            .arg("-C")
            .arg(root())
            .args(["ls-files", "-z"])
            .output()
            .unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout)
            .unwrap()
            .split('\0')
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect()
    })
}

#[test]
fn every_tracked_file_has_a_package_or_a_rule() {
    let g = graph();
    let mut det = Determinator::new(g, g);
    det.set_rules(&rules(g).unwrap()).unwrap();
    let unmatched: Vec<&String> = tracked()
        .iter()
        .filter(|f| matches!(det.match_path(f.as_str(), |_| ()), PathMatch::NoMatches))
        .collect();
    assert!(
        unmatched.is_empty(),
        "files no package or rule matches, each of which would run every test; \
         give them a rule in tools/affected/rules.toml:\n{unmatched:#?}"
    );
}

#[test]
fn the_scanning_tests_are_there() {
    for t in SCANNING_TESTS {
        let file = root().join(format!("crates/greycard-core/tests/{t}.rs"));
        assert!(
            file.exists(),
            "{} is gone; change SCANNING_TESTS",
            file.display()
        );
    }
}

/// `path` with its `.` and `..` folded away, without touching the disk.
fn normal(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            c => out.push(c),
        }
    }
    out
}

/// The string literal starting at `text[at..]`, if one does.
fn literal(text: &str, at: usize) -> Option<&str> {
    let rest = text[at..].trim_start().strip_prefix('"')?;
    rest.find('"').map(|end| &rest[..end])
}

/// Every file outside its own crate a crate's code reads by a literal
/// path: `include_str!` and `include_bytes!` (relative to the file),
/// and `.join("..")` close after `CARGO_MANIFEST_DIR` (relative to the
/// crate). Paths into target/, and the workspace root or crates/
/// folder themselves (the scanning tests'), are left out.
fn reads_outside() -> BTreeSet<(String, String)> {
    let root = root();
    let mut found = BTreeSet::new();
    for file in tracked()
        .iter()
        .filter(|f| f.starts_with("crates/") && f.ends_with(".rs"))
    {
        let krate: PathBuf = Path::new(file).components().take(2).collect();
        let text = std::fs::read_to_string(root.join(file)).unwrap();
        let mut targets = Vec::new();
        for mac in ["include_str!(", "include_bytes!("] {
            for (at, _) in text.match_indices(mac) {
                if let Some(lit) = literal(&text, at + mac.len()) {
                    targets.push(Path::new(file).parent().unwrap().join(lit));
                }
            }
        }
        for (at, _) in text.match_indices(".join(") {
            let before = &text[at.saturating_sub(120)..at];
            if !before.contains("CARGO_MANIFEST_DIR") {
                continue;
            }
            if let Some(lit) = literal(&text, at + ".join(".len())
                && lit.starts_with("..")
            {
                targets.push(krate.join(lit));
            }
        }
        for t in targets {
            let t = normal(&t);
            let s = t.to_string_lossy().replace('\\', "/");
            if t.starts_with(&krate)
                || s.contains('{')
                || s.starts_with("target")
                || s.is_empty()
                || s == "crates"
            {
                continue;
            }
            found.insert((krate.to_string_lossy().into_owned(), s));
        }
    }
    found
}

#[test]
fn a_file_read_from_outside_a_crate_reaches_it() {
    let g = graph();
    let reads = reads_outside();
    assert!(
        reads.len() > 5,
        "the scan found almost nothing outside the crates; is it still looking? {reads:?}"
    );
    let mut wrong = Vec::new();
    for (krate, target) in &reads {
        let name = g
            .workspace()
            .member_by_path(krate.as_str())
            .unwrap_or_else(|_| panic!("{krate} is no workspace member"))
            .name();
        // A folder stands for the files in it.
        let files: Vec<&String> = tracked()
            .iter()
            .filter(|f| *f == target || f.starts_with(&format!("{target}/")))
            .collect();
        if files.is_empty() {
            wrong.push(format!("{krate} reads {target}, which git does not track"));
            continue;
        }
        for f in files {
            let s = select(g, g, &[Utf8Path::new(f)]).unwrap();
            if !s.all && !s.packages.contains(name) {
                wrong.push(format!(
                    "{krate} reads {f}, and a change to it does not reach {name}"
                ));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "add these to tools/affected/rules.toml:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn a_docs_change_reaches_nothing_and_a_lock_change_everything() {
    let g = graph();
    let docs = select(g, g, &[Utf8Path::new("docs/roadmap.md")]).unwrap();
    assert_eq!(docs.filterset(), "none()");
    let lock = select(g, g, &[Utf8Path::new("Cargo.lock")]).unwrap();
    assert_eq!(lock.filterset(), "all()");
}

#[test]
fn a_slint_change_reaches_the_window_and_the_scans() {
    let g = graph();
    let s = select(g, g, &[Utf8Path::new("crates/greycard-slint/ui/app.slint")]).unwrap();
    assert_eq!(
        s.filterset(),
        "package(=greycard-slint) | package(=greycard-ui) \
         | binary_id(=greycard-core::layering) | binary_id(=greycard-core::scratch_removal)"
    );
}
