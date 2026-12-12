//! The timed gate's one budget, from a cache-miss resolution to the probes.
//!
//! The timed CLI gate normally reads the fixture graph the preparation
//! cached, which costs one local file read and no budget at all; a record
//! whose key names the current inputs, target selection, environment,
//! toolchain and specifications describes exactly the graph the queries
//! would resolve. A miss resolves the graph live under this budget. The live
//! resolution runs the fixture's dependency-closure query, the metadata query
//! that gives the ownership case its independent evidence, and the two
//! toolchain probes.
//! They share one [`nested_cargo::Deadline`], so a query that succeeds late
//! leaves the probes only what remains rather than a fresh allowance each. The
//! functions here are that hand-off. Each takes the query as a parameter, and
//! the inner two take the family's inputs as a value, so a regression can
//! spend the budget in the query without the result depending on how long the
//! inputs took to hash.

use std::{path::PathBuf, time::Duration};

use eyre::Result;

use super::{
    cli_preparation,
    ensure_gated_with,
    fixture_dir,
    graph_cache,
    nested_build,
    nested_cargo,
    owned_units,
};

/// A family description, its child environment, and the budget left for the
/// probes.
pub(super) type Described = (
    nested_cargo::Preparation,
    nested_cargo::NestedCargoEnv,
    nested_cargo::Deadline,
);

/// What [`cli_preparation`] resolves: the child environment, the target root
/// and the input hash.
pub(super) type Inputs = (nested_cargo::NestedCargoEnv, PathBuf, String);

/// The gate's deadline and the limit each live resolution query is held to.
///
/// The two travel together because every query is bounded by whichever is
/// sooner. For the timed gate they are the same figure; the named preparation
/// test passes its own period for both. A cache hit runs no query and does not
/// consult either.
#[derive(Clone, Copy)]
pub(super) struct Budget {
    /// The deadline every command in the gate is charged against.
    pub(super) deadline: nested_cargo::Deadline,
    /// The most each live graph query may take by itself.
    pub(super) query_limit: Duration,
}

impl Budget {
    /// A budget of `period`, starting now, whose query may use all of it.
    pub(super) fn starting_now(period: Duration) -> Self {
        Self {
            deadline: nested_cargo::Deadline::starting_now(period),
            query_limit: period,
        }
    }
}

/// Describe the family around units that are already resolved.
///
/// A cached read is the timed default, so its description spends no budget;
/// the deadline is returned untouched for the probes. The live-resolution
/// path builds the same description after its acquisition, charging the
/// acquisition against that same deadline.
///
/// # Errors
///
/// Returns the target-directory error from the description.
pub(super) fn described_from_units(
    inputs: Inputs,
    budget: Budget,
    owned: Vec<String>,
) -> Result<Described> {
    let (preparation, child_env) = describe(inputs, owned)?;
    Ok((preparation, child_env, budget.deadline))
}

/// Build the family's description around the units it `owned`.
///
/// Whatever time this takes falls after the query and before the probes, so
/// it is charged to the probes through the deadline the gate receives.
///
/// # Errors
///
/// Returns the target-directory error from the description.
fn describe(
    inputs: Inputs,
    owned: Vec<String>,
) -> Result<(nested_cargo::Preparation, nested_cargo::NestedCargoEnv)> {
    let (child_env, target_root, hash) = inputs;
    let mut preparation = nested_cargo::Preparation::new(
        nested_cargo::Sources::new("cargo-bdd-cli", env!("CARGO_PKG_VERSION"), hash),
        nested_cargo::Directories::new(
            target_root,
            // The fixture's own directory, because that is where every nested
            // `cargo bdd steps` for this family runs. Cargo resolves a relative
            // `CARGO_HOME` and a relative `RUSTC` against the command's
            // directory, so recording the stamped target root instead would
            // have the identity probe read a different tree than the build.
            fixture_dir(),
        ),
        child_env.clone(),
    )?;
    preparation.owned_packages = owned;
    Ok((preparation, child_env))
}

/// Describe the timed family from the cached graph, resolving only on a miss.
///
/// This is the timed default: a cache hit is a local file read and spends no
/// budget, so the probes receive the whole period. Under nextest a miss is
/// refused by name; outside nextest it is resolved live, with both queries
/// charged against the returned deadline.
///
/// The graph is returned beside the description because the ownership
/// regression compares the declaration against the same record the gate used.
///
/// # Errors
///
/// As [`cli_preparation`], [`graph_cache::load_or_refresh`], and
/// [`described_from_units`].
pub(super) fn timed_preparation(
    period: Duration,
    under_nextest: bool,
) -> Result<(Described, graph_cache::FixtureGraph)> {
    let budget = Budget::starting_now(period);
    let inputs = cli_preparation()?;
    timed_preparation_with(inputs, budget, |inputs, budget| {
        graph_cache::load_or_refresh(inputs, budget, under_nextest)
    })
}

/// Describe the timed family from an acquisition the caller supplies.
///
/// Production reaches this through [`timed_preparation`] with the cached-graph
/// loader. A regression supplies a slow or refusing acquisition and drives the
/// same deadline composition: the acquisition is charged against `budget` by
/// its own implementation, and the description and probes then receive that
/// same deadline rather than a fresh allowance.
///
/// # Errors
///
/// As `acquire` and [`described_from_units`].
pub(super) fn timed_preparation_with<A>(
    inputs: Inputs,
    budget: Budget,
    acquire: A,
) -> Result<(Described, graph_cache::FixtureGraph)>
where
    A: FnOnce(&Inputs, Budget) -> Result<graph_cache::FixtureGraph>,
{
    let graph = acquire(&inputs, budget)?;
    let described = described_from_units(inputs, budget, owned_units(graph.closure().to_vec()))?;
    Ok((described, graph))
}

/// Admit the cached graph through a supplied query seam.
///
/// Production passes [`graph_cache::CargoQueries`]; a regression passes a
/// recording or refusing implementation so it exercises the real admission
/// composition without spawning a package-resolving process.
///
/// # Errors
///
/// As [`graph_cache::load_or_refresh_with`].
pub(super) fn fixture_graph_with(
    inputs: &Inputs,
    deadline: nested_cargo::Deadline,
    under_nextest: bool,
    queries: &mut dyn graph_cache::GraphQueries,
) -> std::io::Result<graph_cache::FixtureGraph> {
    let budget = Budget {
        deadline,
        query_limit: super::closure::TIMED_GRAPH_QUERY_TIMEOUT,
    };
    graph_cache::load_or_refresh_with(inputs, budget, under_nextest, |environment, budget| {
        graph_cache::resolve_live_with(environment, budget, queries)
    })
    .map_err(|error| std::io::Error::other(format!("{error:#}")))
}

/// The timed gate, from one `period` through the graph record to the probes.
///
/// The budget starts before the inputs are resolved, so the whole gate is
/// inside it. A cache-miss resolution and both identity probes are charged
/// against it, so no later command starts with an allowance the earlier ones
/// spent. The resolution runs in the fixture build's environment.
///
/// # Errors
///
/// As [`timed_preparation`] and [`ensure_gated_with`].
pub(super) fn gate_within(period: Duration, under_nextest: bool) -> Result<()> {
    let ((preparation, child_env, deadline), _graph) = timed_preparation(period, under_nextest)?;
    ensure_gated_with(&preparation, under_nextest, deadline, || {
        nested_build::capture_preparation(&child_env)
    })
}
