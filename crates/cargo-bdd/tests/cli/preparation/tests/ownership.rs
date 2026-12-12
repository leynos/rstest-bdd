//! The ownership list this family declares, exercised against the real list.
//!
//! [`super::closure::fixture_dependency_closure`] is the family's *declaration*: the
//! packages its preparation builds, so the units its stamp may speak for. The
//! harness's own ownership tests can only prove the mechanism works for
//! whichever list a case supplies. Neither half on its own catches a list that
//! has drifted from the fixture's actual dependency graph: the mechanism stays
//! correct while the declaration quietly omits a crate the build compiles. The
//! cases here drive the list the family actually uses, so a missing entry fails
//! here rather than as a rebuild inside a timed assertion.
//!
//! Most of the workspace crates named are *transitive*. Only `rstest-bdd` and
//! `rstest-bdd-macros` appear in the fixture's manifest; `rstest-bdd` pulls in
//! `rstest-bdd-patterns` and `rstest-bdd-policy`, and `rstest-bdd-macros` pulls
//! in those two plus `rstest-bdd-harness`. A list built from the manifest alone
//! covers the direct edges and leaves the rest unprotected, which is the defect
//! these cases exist to catch one level down.
//!
//! The graph is read from the record [`super::graph_cache`] caches, not from a
//! live query. `cargo tree` and `cargo metadata` both take the shared
//! package-cache lock, and a wait on that lock can outlast this binary's
//! period while saying nothing about the declaration under test. The record
//! carries both halves — the tree closure and the independent metadata
//! evidence — and is admitted against the same input hash the build stamp
//! uses, so a stale record cannot speak for current inputs.

use std::fs;

use super::{FIXTURE_PACKAGE, budget, graph_cache, nested_cargo};
use crate::preparation::closure::{TIMED_GRAPH_QUERY_TIMEOUT, fixture_dependency_closure};

/// The family's declared packages, read from the cached fixture graph.
///
/// The record is written by the preparation test under its own budget; this
/// case reads it instead of spawning `cargo tree`. Both graph queries take the
/// shared package-cache lock, and on a busy development host a lock wait can
/// outlast this binary's 180 s period, which would fail the case for a
/// condition unrelated to the declaration it checks.
///
/// A miss under nextest is refused by name: the prepared tree is what makes
/// the record available, so the remedy is the preparation itself. Under plain
/// `cargo test` the miss resolves live, matching that runner's lazy
/// preparation path.
///
/// # Errors
///
/// Returns the admission or resolution error as an [`std::io::Error`], because
/// the shared preparation fixtures in this module cannot return `eyre`.
fn declared_packages(deadline: nested_cargo::Deadline) -> std::io::Result<Vec<String>> {
    fixture_graph(deadline).map(graph_cache::FixtureGraph::into_closure)
}

/// The fixture's cached graph, admitted against the current input hash.
///
/// The timed bound rather than the preparation's: every case here runs in the
/// `cargo-bdd::cli` binary under its 180 s period. On a cache hit no query
/// runs; on a lazy miss the bound covers both halves of the live resolution.
///
/// # Errors
///
/// As [`declared_packages`], and the input-hash error from
/// [`super::cli_preparation`].
fn fixture_graph(deadline: nested_cargo::Deadline) -> std::io::Result<graph_cache::FixtureGraph> {
    let inputs =
        super::cli_preparation().map_err(|error| std::io::Error::other(error.to_string()))?;
    fixture_graph_from(&inputs, deadline, nested_cargo::running_under_nextest())
}

/// The admission half of [`fixture_graph`], with everything supplied.
///
/// Split out so the regression in `tests::graph_cache::warmup` can drive this
/// consumer against a scratch record and a spent deadline: on a hit the record
/// is still admitted, while a miss is refused by the deadline before Cargo is
/// spawned. That is what makes the case evidence that the timed consumer reads
/// the preparation's record rather than resolving its own graph.
///
/// # Errors
///
/// As [`graph_cache::load_or_refresh`].
pub(super) fn fixture_graph_from(
    inputs: &budget::Inputs,
    deadline: nested_cargo::Deadline,
    under_nextest: bool,
) -> std::io::Result<graph_cache::FixtureGraph> {
    let budget = budget::Budget {
        deadline,
        query_limit: TIMED_GRAPH_QUERY_TIMEOUT,
    };
    graph_cache::load_or_refresh(inputs, budget, under_nextest)
        .map_err(|error| std::io::Error::other(format!("{error:#}")))
}

/// A scratch preparation carrying the real family's ownership list.
///
/// The harness's own fixtures live in another crate, so this builds the shape
/// here: one profile below a target root holding compiled units and a
/// fingerprint store, and a stamp root of its own. The ownership list is the
/// family's, not a copy of it — that is the whole point of the case.
///
/// A unit and a record set are written for every declared package, because the
/// preparation now holds the declaration to the record: a package named in
/// `owned_packages` that contributed no artefact is refused. Writing them all
/// keeps the fixture truthful about what it built, so a case's refusal can only
/// come from the eviction it performs.
/// The declaration is resolved by the caller and threaded through rather than
/// read here: the closure costs one `cargo tree` subprocess, which takes the
/// package-cache lock. Resolving it per iteration would repeat that wait once
/// for every crate the caller evicts, against a budget the case shares with the
/// rest of the suite. The declaration cannot change between iterations — it is
/// the same fixture, resolved offline and locked — so it is resolved once.
fn family_preparation(
    scratch: &std::path::Path,
    packages: Vec<String>,
) -> std::io::Result<(nested_cargo::Preparation, std::path::PathBuf)> {
    let target = scratch.join("target");
    let profile = target.join(nested_cargo::DEFAULT_PROFILE);
    let deps = profile.join("deps");
    fs::create_dir_all(&deps)?;
    let store = profile.join(".fingerprint");
    fs::create_dir_all(&store)?;

    let environment = nested_cargo::env_from_vars(
        Vec::new(),
        Some(&target),
        nested_cargo::ProfileDestination::Caller,
    )?;
    let mut preparation = nested_cargo::Preparation::new(
        nested_cargo::Sources::new("cargo-bdd-cli", "test", "hash"),
        nested_cargo::Directories::new(scratch.join("stamp-root"), scratch.join("stamp-root")),
        environment,
    )?;
    preparation.owned_packages = packages;

    // One unit and one record set per package the family claims, named the way
    // Cargo names them: a hyphenated record directory, and an underscored
    // library output. Both carry the same 16-hex-digit metadata hash, which is
    // what pairs an output with the record that keeps it current.
    for package in &preparation.owned_packages {
        let stem = package.replace('-', "_");
        let unit = format!("{stem}-0123456789abcdef");
        fs::write(deps.join(format!("{unit}.d")), b"dep-info")?;
        fs::write(deps.join(format!("lib{unit}.rlib")), b"unit")?;
        let records = store.join(format!("{package}-0123456789abcdef"));
        fs::create_dir_all(&records)?;
        fs::write(records.join("lib-record"), b"record")?;
    }
    Ok((preparation, profile))
}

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
const REQUIRED_DEPENDENCIES: &[&str] = &[
    "rstest-bdd",
    "rstest-bdd-macros",
    "rstest-bdd-harness",
    "rstest-bdd-patterns",
    "rstest-bdd-policy",
];

/// The declaration covers every workspace crate the fixture's manifest reaches.
///
/// The independent evidence is the `cargo metadata` record the preparation
/// cached, not a compile and not a live query: the record resolves the
/// fixture's own manifest and lockfile and reports every package without
/// building one, and reading it spends no part of this binary's 180 s period
/// waiting on the shared package-cache lock. The two graph queries take that
/// lock, and on a busy development host a lock wait can outlast the period
/// while the declaration itself is perfectly valid.
///
/// A *containment* rather than an equality, unlike the harness's version of this
/// case. The declaration is the fixture's whole closure — registry packages
/// included, because their units are compiled into the same profile and a
/// removed fingerprint record rebuilds them all the same — while this case's
/// restated expectation names only the workspace crates. Checking that those
/// five are all present is the claim that would otherwise go stale silently: the
/// mechanism stays correct while a crate the manifest gains disappears from the
/// declaration.
///
/// The record is admitted against the same inputs and build environment the
/// build stamp records, so a source, lockfile, target or compiler change makes
/// it stale rather than letting an older graph speak for newer inputs. Under
/// nextest a missing or stale record is refused by name, naming the
/// preparation command; plain `cargo test` reads a hit too, and resolves a miss
/// live.
#[test]
fn the_declaration_covers_the_fixtures_workspace_dependencies() {
    let deadline = nested_cargo::Deadline::starting_now(TIMED_GRAPH_QUERY_TIMEOUT);
    let graph = fixture_graph(deadline).expect("the fixture graph must be cached");
    let metadata = graph
        .metadata()
        .expect("the cached fixture metadata must parse");
    let resolve = metadata.resolve.as_ref().expect("a resolved graph");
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
        .expect("the fixture is in its own manifest");
    let nodes: std::collections::BTreeMap<_, _> =
        resolve.nodes.iter().map(|node| (&node.id, node)).collect();
    let mut reached = std::collections::BTreeSet::new();
    let mut pending = vec![&fixture.id];
    while let Some(id) = pending.pop() {
        if !reached.insert(id) {
            continue;
        }
        if let Some(node) = nodes.get(id) {
            pending.extend(node.deps.iter().map(|dep| &dep.pkg));
        }
    }

    // Only this checkout's packages: a registry crate is immutable, so the
    // restated expectation names the workspace crates the fixture reaches.
    let local: std::collections::BTreeSet<String> = reached
        .into_iter()
        .filter_map(|id| packages.get(id))
        .filter(|package| package.source.is_none() && package.name.as_str() != FIXTURE_PACKAGE)
        .map(|package| package.name.to_string())
        .collect();
    assert_eq!(
        local,
        REQUIRED_DEPENDENCIES
            .iter()
            .map(|name| (*name).to_owned())
            .collect::<std::collections::BTreeSet<String>>(),
        "the restated expectation drifted from the fixture's own graph; update it only together \
         with the declaration"
    );

    // The declaration half of the same record. The closure and the metadata
    // were produced by two separate Cargo commands, so the comparison remains
    // between independent evidence rather than between a value and itself.
    let declared: std::collections::BTreeSet<String> = graph.into_closure().into_iter().collect();
    let missing: Vec<&String> = local.difference(&declared).collect();
    assert!(
        missing.is_empty(),
        "the declaration must cover every workspace crate the fixture compiles; missing \
         {missing:?}. A crate left out of `owned_packages` is filtered out of both the recorded \
         and the present name lists, so an eviction of it passes the gate and the timed suite \
         rebuilds it"
    );
}

/// Evicting any required crate's fingerprint records must fail the gate.
///
/// The declaration is what decides whether an eviction is visible at all: a
/// crate absent from `owned_packages` is filtered out of both the recorded and
/// the present name lists, compares equal to itself, and passes. Each crate is
/// therefore evicted in turn from a profile that has *already* been prepared
/// and stamped, and the gate must refuse every one.
#[test]
fn evicting_each_required_crate_fails_the_gate() -> std::io::Result<()> {
    // Read once from the cached record: the declaration is the same for every
    // iteration, and a cache hit runs no query at all. A lazy miss under
    // `cargo test` would resolve the graph once, under this deadline.
    let packages = declared_packages(nested_cargo::Deadline::starting_now(
        TIMED_GRAPH_QUERY_TIMEOUT,
    ))?;
    let declared: std::collections::BTreeSet<&str> = packages.iter().map(String::as_str).collect();
    for package in REQUIRED_DEPENDENCIES {
        assert!(
            declared.contains(package),
            "the family must declare {package}: preparing the fixture compiles it, and Cargo \
             rebuilds a crate whose fingerprint records went"
        );
    }

    for package in REQUIRED_DEPENDENCIES {
        let scratch = tempfile::tempdir()?;
        let (preparation, profile) = family_preparation(scratch.path(), packages.clone())?;
        nested_cargo::prepare_now(&preparation, || {
            Ok(nested_cargo::PreparationSummary::default())
        })
        .expect("the fixture profile must prepare and stamp");

        let records = profile.join(format!(".fingerprint/{package}-0123456789abcdef"));
        assert!(
            records.is_dir(),
            "the fixture must write {package}'s records"
        );
        fs::remove_dir_all(&records)?;

        let error = nested_cargo::ensure_prepared_building(&preparation, true, || {
            panic!("a timed test must never prepare")
        })
        .expect_err("an evicted dependency must fail the gate");
        let message = error.to_string();
        assert!(
            message.contains(package),
            "the refusal must name {package}, not just the profile: {message}"
        );
    }
    Ok(())
}

#[test]
fn the_closure_query_runs_in_the_environment_it_is_given() -> std::io::Result<()> {
    // The query has to resolve the graph the fixture build resolves, so it
    // runs in the build's environment and not this process's. An empty Cargo
    // home is what shows which one it used: resolved offline, the fixture's
    // registry dependencies cannot be found there, so the query fails. A query
    // that ignored the environment it was handed would read this process's
    // Cargo home and succeed.
    let (environment, ..) =
        super::cli_preparation().map_err(|error| std::io::Error::other(error.to_string()))?;
    let empty_home = tempfile::tempdir()?;
    let isolated = nested_cargo::env_from_vars(
        environment
            .iter()
            .filter(|(key, _)| key.as_os_str() != "CARGO_HOME")
            .map(|(key, value)| (key.clone(), value.clone()))
            .chain([("CARGO_HOME".into(), empty_home.path().into())])
            .collect(),
        None,
        nested_cargo::ProfileDestination::Caller,
    )?;
    assert_eq!(
        isolated.get("CARGO_HOME"),
        Some(empty_home.path().as_os_str()),
        "the isolated environment must carry the empty Cargo home"
    );

    let error = fixture_dependency_closure(&isolated, TIMED_GRAPH_QUERY_TIMEOUT)
        .expect_err("a query run in an empty Cargo home cannot resolve registry packages");
    let text = format!("{error:#}");
    assert!(
        text.contains("`cargo tree` failed"),
        "the failure must be the query's own, got: {text}"
    );
    assert!(
        text.contains("make prefetch-fixture-deps"),
        "a cold cache must be told its remedy, got: {text}"
    );

    // The control: the query command must carry the environment it was
    // given. A cached non-empty closure cannot prove that — it shows only that
    // an earlier resolution succeeded — and a live control query would take
    // the shared package-cache lock again, which is the exposure this cache
    // exists to remove.
    let command = super::closure::closure_command(&isolated);
    let variables: std::collections::BTreeMap<_, _> = command
        .get_envs()
        .map(|(key, value)| (key.to_owned(), value.map(std::ffi::OsStr::to_owned)))
        .collect();
    assert_eq!(
        variables.get(std::ffi::OsStr::new("CARGO_HOME")),
        Some(&Some(empty_home.path().as_os_str().to_owned())),
        "the query command must carry the empty Cargo home it was given, or it could read this \
         process's cache instead"
    );
    // The flag is the other half of the offline contract: the child starts
    // from an empty environment, so an inherited variable cannot revoke it.
    let arguments: Vec<&std::ffi::OsStr> = command.get_args().collect();
    assert!(
        arguments.contains(&std::ffi::OsStr::new("--frozen")),
        "the tree query must resolve offline: {arguments:?}"
    );
    Ok(())
}
