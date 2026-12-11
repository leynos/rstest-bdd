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
//! queries used. A fixture, workspace or Cargo configuration edit, or a
//! `CARGO_BUILD_TARGET` change, therefore makes it stale rather than letting
//! an older graph speak for newer inputs. It lives under the target root, so
//! evicting that directory evicts the record together with the artefacts it
//! describes and the next successful preparation writes it again.
//!
//! A miss is not repaired by a timed assertion under nextest: the assertion
//! refuses with the preparation command, exactly as a missing stamp does.
//! Under plain `cargo test`, where lazy preparation is the documented
//! behaviour, the miss resolves the graph live and stores the result.
//!
//! The record's key lives in the `record` submodule, its file I/O in
//! `record::io`, and the live queries that produce a miss's answer in `live`.

use std::path::Path;

use camino::{Utf8Path, Utf8PathBuf};
use eyre::Result;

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

/// Admit the graph under nextest, or always resolve it under `cargo test`.
///
/// Under nextest the preparation test has already written the record and a
/// stale stamp refuses the assertion, so a cache hit is safe. Under plain
/// `cargo test` no stamp check precedes this read, and the toolchain identity
/// is not part of the key: a global rustup default change would otherwise let
/// a cached closure describe the new toolchain to a preparation that then
/// stamps it. Resolving live costs two bounded queries on a runner with no
/// assertion period, which is the safety that path can afford.
///
/// # Errors
///
/// As [`load_or_resolve`], [`refresh`], [`utf8_root`], and
/// [`live::resolve_live`]'s errors.
pub(super) fn load_or_refresh(
    inputs: &Inputs,
    budget: Budget,
    under_nextest: bool,
) -> Result<FixtureGraph> {
    if under_nextest {
        let target_root = utf8_root(&inputs.1)?;
        let key = record_key(inputs)?;
        return load_or_resolve(&target_root, &key, true, || {
            live::resolve_live(&inputs.0, budget)
        });
    }
    refresh(inputs, budget)
}

/// Resolve the graph live and store it, without consulting the cache.
///
/// The preparation test is the warm-up, so it always resolves under its own
/// budget. The key cannot name every input — a global toolchain change, for
/// example — and a preparation that reused a cached record for such a change
/// would leave a stale declaration behind the new stamp. Resolving here makes
/// the record match the environment the build is about to run in.
///
/// # Errors
///
/// As [`live::resolve_live`], [`record_key`], [`record::ensure_key_stable`] and
/// [`store`].
pub(super) fn refresh(inputs: &Inputs, budget: Budget) -> Result<FixtureGraph> {
    let target_root = utf8_root(&inputs.1)?;
    let key = record_key(inputs)?;
    let graph = live::resolve_live(&inputs.0, budget)?;
    record::ensure_key_stable(&key, inputs)?;
    store(&target_root, &key, &graph)?;
    Ok(graph)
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
