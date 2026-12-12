//! The declaration's coverage of the fixture's resolved local packages.
//!
//! The family's declaration is the closure its preparation builds. This module
//! names the workspace crates that closure must cover independently of the
//! declaration, and holds the comparison shared by the timed ownership case and
//! the regression that drives its admission seam.

use crate::preparation::{FIXTURE_PACKAGE, graph_cache};

/// The workspace crates this family's preparation must vouch for, named
/// independently.
///
/// Deliberately *not* read from the declaration. A case that iterated the
/// declaration would inherit every omission it is meant to catch: drop a crate
/// from the list and the loop simply stops checking it, so the case passes
/// whether or not the defect is present.
///
/// Every entry but the first two is transitive. The fixture's manifest names
/// only `rstest-bdd` and `rstest-bdd-macros`; `rstest-bdd` pulls in
/// `rstest-bdd-patterns` and `rstest-bdd-policy`, and `rstest-bdd-macros` pulls
/// in those two plus `rstest-bdd-harness`. All five are compiled by the
/// preparation, so all five have to be declared.
pub(in crate::preparation) const REQUIRED_DEPENDENCIES: &[&str] = &[
    "rstest-bdd",
    "rstest-bdd-macros",
    "rstest-bdd-harness",
    "rstest-bdd-patterns",
    "rstest-bdd-policy",
];

/// Check the cached declaration against the fixture's resolved local packages.
///
/// Shared with the regression in `tests::graph_cache::warmup`, so the case
/// that drives the admission seam runs the same comparison the timed case
/// runs rather than restating it.
///
/// # Errors
///
/// Returns the metadata parse error, the missing-resolve error, and the
/// refusals naming a drifted expectation or an omitted workspace crate.
pub(in crate::preparation) fn declaration_is_covered(
    graph: &graph_cache::FixtureGraph,
) -> eyre::Result<()> {
    let metadata = graph.metadata()?;
    let resolve = metadata
        .resolve
        .as_ref()
        .ok_or_else(|| eyre::eyre!("the cached fixture metadata must have a resolved graph"))?;
    let packages: std::collections::BTreeMap<_, _> = metadata
        .packages
        .iter()
        .map(|package| (&package.id, package))
        .collect();

    // Walk the resolved graph from the fixture. `deps` names the package ids
    // each node resolved to, so following them reaches the whole closure
    // without the fixture's sources being compiled.
    let fixture = metadata
        .packages
        .iter()
        .find(|package| package.name.as_str() == FIXTURE_PACKAGE)
        .ok_or_else(|| eyre::eyre!("the fixture is in its own manifest"))?;
    let nodes: std::collections::BTreeMap<_, _> =
        resolve.nodes.iter().map(|node| (&node.id, node)).collect();
    let reached = reached_ids(&fixture.id, &nodes);

    // Only this checkout's packages: a registry crate is immutable, so the
    // restated expectation names the workspace crates the fixture reaches.
    let local: std::collections::BTreeSet<String> = reached
        .into_iter()
        .filter_map(|id| packages.get(id))
        .filter(|package| package.source.is_none() && package.name.as_str() != FIXTURE_PACKAGE)
        .map(|package| package.name.to_string())
        .collect();
    let expected: std::collections::BTreeSet<String> = REQUIRED_DEPENDENCIES
        .iter()
        .map(|name| (*name).to_owned())
        .collect();
    eyre::ensure!(
        local == expected,
        "the restated expectation drifted from the fixture's own graph; update it only together \
         with the declaration"
    );

    // The declaration half of the same record. The closure and the metadata
    // were produced by two separate Cargo commands, so the comparison remains
    // between independent evidence rather than between a value and itself.
    let declared: std::collections::BTreeSet<String> = graph.closure().iter().cloned().collect();
    let missing: Vec<&String> = local.difference(&declared).collect();
    eyre::ensure!(
        missing.is_empty(),
        "the declaration must cover every workspace crate the fixture compiles; missing \
         {missing:?}. A crate left out of `owned_packages` is filtered out of both the recorded \
         and the present name lists, so an eviction of it passes the gate and the timed suite \
         rebuilds it"
    );
    Ok(())
}

/// The package ids reachable from `root` through the resolved dependency edges.
fn reached_ids<'a>(
    root: &'a cargo_metadata::PackageId,
    nodes: &'a std::collections::BTreeMap<&'a cargo_metadata::PackageId, &'a cargo_metadata::Node>,
) -> std::collections::BTreeSet<&'a cargo_metadata::PackageId> {
    let mut reached = std::collections::BTreeSet::new();
    let mut pending = vec![root];
    while let Some(id) = pending.pop() {
        if reached.insert(id) {
            push_dependencies(id, nodes, &mut pending);
        }
    }
    reached
}

/// Queue `id`'s resolved dependency ids for the reachability walk.
fn push_dependencies<'a>(
    id: &'a cargo_metadata::PackageId,
    nodes: &'a std::collections::BTreeMap<&'a cargo_metadata::PackageId, &'a cargo_metadata::Node>,
    pending: &mut Vec<&'a cargo_metadata::PackageId>,
) {
    if let Some(node) = nodes.get(id) {
        pending.extend(node.deps.iter().map(|dep| &dep.pkg));
    }
}
