//! Which of the workspace's tests a change between two commits reaches.
//!
//! determinator (from the guppy project, by the cargo-guppy
//! contributors, MIT OR Apache-2.0) matches every changed file to its
//! package or to a rule in `rules.toml`, compares the two commits'
//! package graphs for dependency changes, and adds everything that
//! depends on what changed. This crate turns that set into a
//! cargo-nextest filterset.

use std::collections::BTreeSet;

use anyhow::Result;
use camino::Utf8Path;
use determinator::{
    Determinator,
    rules::{DeterminatorRules, PathMatch},
};
use guppy::graph::{DependencyDirection, PackageGraph, PackageSource};

/// The path rules for files outside a crate, or read by another
/// crate's tests.
pub const RULES: &str = include_str!("../rules.toml");

/// greycard-core's integration tests that read every crate's sources
/// or manifests (layering also reads docs/architecture.md and
/// fuzz/Cargo.toml). They run whenever anything under crates/ changes,
/// even where greycard-core itself is not affected.
pub const SCANNING_TESTS: [&str; 2] = ["layering", "scratch_removal"];

/// What a change reaches.
#[derive(Debug)]
pub struct Selection {
    /// Every test: a rule said so, or a file matched no rule and no
    /// package.
    pub all: bool,
    /// The workspace packages whose tests run.
    pub packages: BTreeSet<String>,
    /// Whether greycard-core's scanning tests run on their own.
    pub scanning: bool,
    /// The paths that made it everything, each with why.
    pub reasons: Vec<String>,
}

impl Selection {
    /// `all()`, `none()`, or `package(=a) | ... | binary_id(=...)`.
    pub fn filterset(&self) -> String {
        if self.all {
            return "all()".into();
        }
        let mut terms: Vec<String> = self
            .packages
            .iter()
            .map(|p| format!("package(={p})"))
            .collect();
        if self.scanning {
            terms.extend(
                SCANNING_TESTS
                    .iter()
                    .map(|t| format!("binary_id(=greycard-core::{t})")),
            );
        }
        match terms.is_empty() {
            true => "none()".into(),
            false => terms.join(" | "),
        }
    }
}

/// The rules: a generated one for each path package outside the
/// workspace (the vendored femtovg renderer), marking the workspace
/// packages that depend on it, then `rules.toml`.
pub fn rules(graph: &PackageGraph) -> Result<DeterminatorRules> {
    let mut generated = String::new();
    for p in graph.packages().filter(|p| !p.in_workspace()) {
        if let PackageSource::Path(dir) = p.source() {
            let dependents: BTreeSet<&str> = graph
                .query_reverse([p.id()])?
                .resolve()
                .packages(DependencyDirection::Forward)
                .filter(|d| d.in_workspace())
                .map(|d| d.name())
                .collect();
            let dependents: Vec<&str> = dependents.into_iter().collect();
            let dir = dir.as_str().trim_end_matches('/');
            generated += &format!(
                "[[path-rule]]\nglobs = [\"{dir}/**\"]\nmark-changed = {dependents:?}\n\n"
            );
        }
    }
    Ok(DeterminatorRules::parse(&format!("{generated}{RULES}"))?)
}

/// What the change from `old` to `new`, touching `paths` (relative to
/// the workspace root), reaches.
pub fn select(old: &PackageGraph, new: &PackageGraph, paths: &[&Utf8Path]) -> Result<Selection> {
    let mut det = Determinator::new(old, new);
    det.set_rules(&rules(new)?)?;
    det.add_changed_paths(paths.iter().copied());
    let reasons: Vec<String> = paths
        .iter()
        .filter_map(|p| match det.match_path(p, |_| ()) {
            PathMatch::RuleMatchedAll => Some(format!("{p} (rule)")),
            PathMatch::NoMatches => Some(format!("{p} (no package or rule)")),
            _ => None,
        })
        .collect();
    let set = det.compute();
    let members: BTreeSet<String> = new.workspace().iter().map(|p| p.name().into()).collect();
    let packages: BTreeSet<String> = set
        .affected_set
        .packages(DependencyDirection::Forward)
        .filter(|p| p.in_workspace())
        .map(|p| p.name().into())
        .collect();
    let all = !reasons.is_empty() || packages == members;
    let scanning = !all
        && !packages.contains("greycard-core")
        && paths.iter().any(|p| {
            p.starts_with("crates") || *p == "docs/architecture.md" || *p == "fuzz/Cargo.toml"
        });
    Ok(Selection {
        all,
        packages: if all { members } else { packages },
        scanning,
        reasons,
    })
}
