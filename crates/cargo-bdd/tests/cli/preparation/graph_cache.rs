//! The CLI fixture's resolved graph, cached for the timed tests.
//!
//! `cargo tree` and `cargo metadata` both take the shared package-cache lock.
//! On a development host where several agents compile at once that lock can be
//! held far longer than the `cargo-bdd::cli` binary's 180 s nextest period, so
//! a timed assertion that spawns either command can be killed while the
//! fixture itself is perfectly resolvable. The preparation test resolves both
//! once, under its own budget, and stores them here; the timed tests read the
//! record instead of spawning a package-resolving Cargo.
//!
//! The record is keyed by the family's build input hash — the same hash the
//! preparation stamp records — together with the target selection the graph
//! queries used, the host identity, a digest of the build-relevant
//! environment, the resolved Cargo and compiler identities, and the contents
//! of every target specification they name. A fixture, workspace or Cargo
//! configuration edit, a `CARGO_BUILD_TARGET` change, a compiler change or a
//! specification edit therefore makes it stale rather than letting an older
//! graph speak for newer inputs. It lives under the target root, so evicting
//! that directory evicts the record together with the artefacts it describes
//! and the next successful preparation writes it again.
//!
//! A hit is read, not re-queried, under either runner. A miss is not repaired
//! by a timed assertion under nextest: the assertion refuses with the
//! preparation command, exactly as a missing stamp does. Under plain
//! `cargo test`, where lazy preparation is the documented behaviour, the miss
//! resolves the graph live and stores the result. The record is refused at
//! both publication and admission unless its closure is non-empty, its
//! metadata parses and resolves the fixture as the root, every edge names a
//! listed package, and every closure name is reachable from the fixture, so a
//! truncated or partial file cannot stand in as evidence.
//!
//! The record's key lives in the `record` submodule, its file I/O in
//! `record::io`, and the live queries that produce a miss's answer in `live`.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use camino::{Utf8Path, Utf8PathBuf};
use eyre::Result;
use rstest_bdd_harness::nested_cargo;

use super::budget::{Budget, Inputs};

#[path = "graph_cache/live.rs"]
mod live;
#[path = "graph_cache/record.rs"]
mod record;

pub(super) use record::{load, record_key, store};

/// The graph evidence the timed tests read.
#[derive(Debug, Clone)]
pub(super) struct FixtureGraph {
    /// The packages the fixture's tree resolves to, as `cargo tree` names them.
    closure: Vec<String>,
    /// The raw `cargo metadata --format-version 1` output.
    metadata_json: String,
}

impl FixtureGraph {
    /// The tree's package names, in the order `cargo tree` printed them.
    #[must_use]
    pub(super) fn closure(&self) -> &[String] { &self.closure }

    /// Consume the graph and return its closure.
    #[must_use]
    pub(super) fn into_closure(self) -> Vec<String> { self.closure }

    /// A graph with only a closure, for regressions that inject acquisition.
    ///
    /// The metadata is left as an empty document because these regressions
    /// exercise the deadline composition, not the evidence's contents.
    #[cfg(test)]
    pub(super) fn synthetic(closure: Vec<String>) -> Self {
        Self {
            closure,
            metadata_json: "{\"packages\":[]}".to_owned(),
        }
    }

    /// Parse the cached independent metadata evidence.
    ///
    /// The evidence is read from the same record the closure comes from, but
    /// it was produced by a separate command: `cargo metadata` reports the
    /// resolved package graph, while the closure names what a build compiles.
    /// Keeping both lets the ownership regression compare the declaration
    /// against a graph it did not derive from the declaration itself.
    ///
    /// # Errors
    ///
    /// Returns the parse error when the record's metadata is not the JSON
    /// `cargo metadata` prints.
    pub(super) fn metadata(&self) -> Result<cargo_metadata::Metadata> {
        cargo_metadata::MetadataCommand::parse(&self.metadata_json)
            .map_err(|error| eyre::eyre!("the cached `cargo metadata` output must parse: {error}"))
    }

    /// Check that the graph carries the evidence admission promises.
    ///
    /// An empty closure names no units, and metadata that does not parse or
    /// does not resolve the fixture leaves the ownership regression without
    /// its independent evidence. A record is refused wherever it is published
    /// or admitted unless both halves name the fixture and its resolved
    /// dependency nodes, every edge names a listed package, and every closure
    /// name is reachable from the fixture.
    ///
    /// # Errors
    ///
    /// Returns the empty-closure refusal, the metadata parse error, the
    /// refusals for metadata that lacks the fixture package, a resolved graph
    /// or the fixture as the resolve root, the unlisted-edge refusal, and the
    /// unreachable-closure refusal.
    pub(super) fn validate(&self) -> Result<()> {
        if self.closure.is_empty() {
            return Err(eyre::eyre!(
                "the fixture graph closure is empty, so it names no units"
            ));
        }
        let metadata = self.metadata()?;
        let packages = package_names(&metadata);
        let fixture = metadata
            .packages
            .iter()
            .find(|package| package.name.as_str() == super::FIXTURE_PACKAGE)
            .ok_or_else(|| {
                eyre::eyre!("the cached metadata does not contain the fixture package")
            })?;
        let resolve = metadata
            .resolve
            .as_ref()
            .ok_or_else(|| eyre::eyre!("the cached metadata has no resolved graph"))?;
        if resolve.nodes.is_empty() {
            return Err(eyre::eyre!(
                "the cached metadata has an empty resolved graph"
            ));
        }
        if resolve.root.as_ref() != Some(&fixture.id) {
            return Err(eyre::eyre!(
                "the cached metadata's resolve root is not the fixture package"
            ));
        }
        let nodes = resolved_nodes(resolve);
        ensure_edges_are_listed(&nodes, &packages)?;
        // The closure is the evidence the declaration is checked against, so
        // every name it holds must be reachable from the fixture through the
        // resolved dependency edges.
        ensure_closure_is_reachable(&self.closure, &fixture.id, &nodes, &packages)
    }
}

/// The metadata's package names, by package id.
fn package_names(metadata: &cargo_metadata::Metadata) -> BTreeMap<cargo_metadata::PackageId, &str> {
    metadata
        .packages
        .iter()
        .map(|package| (package.id.clone(), package.name.as_str()))
        .collect()
}

/// The resolved graph's nodes, by package id.
fn resolved_nodes(
    resolve: &cargo_metadata::Resolve,
) -> BTreeMap<cargo_metadata::PackageId, &cargo_metadata::Node> {
    resolve
        .nodes
        .iter()
        .map(|node| (node.id.clone(), node))
        .collect()
}

/// Refuse a resolved graph that names a package the metadata does not list.
fn ensure_edges_are_listed(
    nodes: &BTreeMap<cargo_metadata::PackageId, &cargo_metadata::Node>,
    packages: &BTreeMap<cargo_metadata::PackageId, &str>,
) -> Result<()> {
    let unlisted = nodes
        .values()
        .flat_map(|node| {
            std::iter::once(&node.id).chain(
                node.dependencies
                    .iter()
                    .chain(node.deps.iter().map(|dependency| &dependency.pkg)),
            )
        })
        .find(|id| !packages.contains_key(*id));
    unlisted.map_or_else(
        || Ok(()),
        |id| {
            Err(eyre::eyre!(
                "the cached graph names a package the metadata does not list: {id}"
            ))
        },
    )
}

/// Refuse a closure that names a package the resolved graph does not reach.
fn ensure_closure_is_reachable(
    closure: &[String],
    root: &cargo_metadata::PackageId,
    nodes: &BTreeMap<cargo_metadata::PackageId, &cargo_metadata::Node>,
    packages: &BTreeMap<cargo_metadata::PackageId, &str>,
) -> Result<()> {
    let reachable = reachable_names(root, nodes, packages);
    closure
        .iter()
        .find(|name| !reachable.contains(name.as_str()))
        .map_or_else(
            || Ok(()),
            |name| {
                Err(eyre::eyre!(
                    "the cached closure names a package the resolved graph does not reach: {name}"
                ))
            },
        )
}

/// The package names reachable from `root` through the resolved dependency
/// edges.
fn reachable_names<'a>(
    root: &cargo_metadata::PackageId,
    nodes: &'a BTreeMap<cargo_metadata::PackageId, &'a cargo_metadata::Node>,
    packages: &'a BTreeMap<cargo_metadata::PackageId, &'a str>,
) -> BTreeSet<&'a str> {
    let mut seen = BTreeSet::new();
    let mut pending = vec![root.clone()];
    while let Some(id) = pending.pop() {
        if seen.insert(id.clone()) {
            push_dependencies(&id, nodes, &mut pending);
        }
    }
    seen.iter()
        .filter_map(|id| packages.get(id).copied())
        .collect()
}

/// Queue `id`'s resolved dependency ids for the reachability walk.
fn push_dependencies(
    id: &cargo_metadata::PackageId,
    nodes: &BTreeMap<cargo_metadata::PackageId, &cargo_metadata::Node>,
    pending: &mut Vec<cargo_metadata::PackageId>,
) {
    if let Some(node) = nodes.get(id) {
        pending.extend(node.dependencies.iter().cloned());
        pending.extend(node.deps.iter().map(|dependency| dependency.pkg.clone()));
    }
}

/// Admit the cached graph, resolving it only where lazy preparation is allowed.
///
/// Under nextest a miss is refused by name: a timed test running in its own
/// process cannot prepare without paying the cost the preparation exists to
/// keep out of it. Under plain `cargo test` the miss is resolved live and the
/// result stored, which keeps a bare `cargo test` usable.
///
/// `resolve` is supplied by the caller so a regression can prove the matched
/// path never runs it, without spawning a package-resolving Cargo.
///
/// # Errors
///
/// Returns the read or parse error from [`load`], the refusal when
/// `under_nextest` and no current record exists, `resolve`'s error, and the
/// store error.
pub(super) fn load_or_resolve<F>(
    target_root: &Utf8Path,
    key: &str,
    under_nextest: bool,
    resolve: F,
) -> Result<FixtureGraph>
where
    F: FnOnce() -> Result<FixtureGraph>,
{
    if let Some(graph) = load(target_root, key)? {
        return Ok(graph);
    }
    if under_nextest {
        return Err(record::cache_miss(target_root));
    }
    let graph = resolve()?;
    store(target_root, key, &graph)?;
    Ok(graph)
}

/// Admit the graph record, resolving only when no current record exists.
///
/// The key names the inputs, the target and host selection, the build-relevant
/// environment and the resolved toolchain, and it hashes every named target
/// specification. A matching record therefore describes exactly the graph the
/// current queries would resolve, so a hit is read rather than re-queried.
/// Under nextest a miss is refused with the preparation command; under plain
/// `cargo test` it is resolved live and stored.
///
/// # Errors
///
/// As [`load_or_refresh_with`]'s errors.
pub(super) fn load_or_refresh(
    inputs: &Inputs,
    budget: Budget,
    under_nextest: bool,
) -> Result<FixtureGraph> {
    load_or_refresh_with(inputs, budget, under_nextest, |environment, budget| {
        live::resolve_live(environment, budget)
    })
}

/// [`load_or_refresh`] with the live resolution supplied by the caller.
///
/// Production passes [`live::resolve_live`]. A regression supplies a fake so
/// it can drive a cold publication, a second warm-up and a timed consumer
/// without spawning a package-resolving Cargo.
///
/// # Errors
///
/// As [`load_or_resolve`], [`utf8_root`], [`record_key`], `resolve`, and the
/// publication guard's errors.
pub(super) fn load_or_refresh_with<R>(
    inputs: &Inputs,
    budget: Budget,
    under_nextest: bool,
    resolve: R,
) -> Result<FixtureGraph>
where
    R: FnOnce(&nested_cargo::NestedCargoEnv, Budget) -> Result<FixtureGraph>,
{
    let target_root = utf8_root(&inputs.1)?;
    let key = record_key(inputs)?;
    load_or_resolve(&target_root, &key, under_nextest, || {
        let graph = resolve(&inputs.0, budget)?;
        // The queries ran after the caller hashed the inputs. If an edit
        // landed in between, `graph` describes the new inputs while `key`
        // names the old ones; publishing it would let the old key later
        // admit the wrong graph. Recompute before the store below.
        record::ensure_key_stable(&key, inputs)?;
        Ok(graph)
    })
}

/// The target root as a UTF-8 path, for the capability-scoped record I/O.
///
/// # Errors
///
/// Returns an error when the root is not valid UTF-8, rather than encoding it
/// lossily and naming a different directory.
fn utf8_root(target_root: &Path) -> Result<Utf8PathBuf> {
    Utf8PathBuf::from_path_buf(target_root.to_path_buf()).map_err(|path| {
        eyre::eyre!(
            concat!(
                "the CLI fixture target root {} is not valid UTF-8, so the graph record ",
                "cannot be named"
            ),
            path.display()
        )
    })
}

// The cases live beside this file so the module keeps its share of the
// repository's line budget.
#[cfg(test)]
#[path = "tests/graph_cache.rs"]
mod tests;
