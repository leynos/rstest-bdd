//! Admission, staleness and diagnostics for the cached fixture graph.
//!
//! Every case here drives the production functions: the record is written and
//! read through [`store`] and [`load`], the admission decision goes through
//! [`load_or_resolve`], and the live resolver is always injected so no case
//! spawns a package-resolving Cargo. That is the property the cache exists to
//! provide, so the tests must not reintroduce the dependency they are proving
//! unnecessary.

use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    path::Path,
};

use rstest_bdd_harness::nested_cargo;

use super::{FixtureGraph, GRAPH_FILE, load, load_or_resolve, metadata_command, store};

/// A graph with the given closure and placeholder metadata.
fn graph(closure: &[&str]) -> FixtureGraph {
    FixtureGraph {
        closure: closure.iter().map(|name| (*name).to_owned()).collect(),
        metadata_json: "{\"packages\":[]}".to_owned(),
    }
}

/// The closure's names, for comparison with a literal.
fn names(graph: &FixtureGraph) -> Vec<&str> { graph.closure().iter().map(String::as_str).collect() }

#[test]
fn a_current_record_is_admitted_without_running_the_resolver() -> eyre::Result<()> {
    // The whole point of the cache: the timed path must reach its answer
    // without spawning Cargo. The resolver fails the case if it runs at all,
    // so the assertion is about the production admission path rather than
    // about a predicate called beside it.
    let scratch = tempfile::tempdir()?;
    store(scratch.path(), "inputs-a", &graph(&["rstest-bdd"]))?;

    let mut resolved = false;
    let admitted = load_or_resolve(scratch.path(), "inputs-a", true, || {
        resolved = true;
        Ok(graph(&["wrong"]))
    })?;

    assert!(
        !resolved,
        "a record written for the current inputs must be admitted without invoking the resolver"
    );
    assert_eq!(
        names(&admitted),
        ["rstest-bdd"],
        "the admitted graph must be the cached record, not a live answer"
    );
    Ok(())
}

#[test]
fn a_record_for_other_inputs_is_never_used() -> eyre::Result<()> {
    // A record that does not match the current key must be treated as absent.
    // Using it would let a graph resolved before a fixture edit speak for the
    // edited fixture, which is exactly the stale-declaration defect the cache
    // must not introduce.
    let scratch = tempfile::tempdir()?;
    store(scratch.path(), "inputs-old", &graph(&["old"]))?;

    let mut resolutions = 0;
    let admitted = load_or_resolve(scratch.path(), "inputs-new", false, || {
        resolutions += 1;
        Ok(graph(&["new"]))
    })?;

    assert_eq!(
        resolutions, 1,
        "a stale record must not be admitted; the resolver must run for the current inputs"
    );
    assert_eq!(
        names(&admitted),
        ["new"],
        "the admitted graph must belong to the current inputs"
    );
    assert_eq!(
        names(&load(scratch.path(), "inputs-new")?.expect("the resolved graph must be stored")),
        ["new"],
        "the lazy resolution must be stored for later timed readers"
    );
    assert!(
        load(scratch.path(), "inputs-old")?.is_none(),
        "the record must carry the new key, so the old key cannot match it"
    );
    Ok(())
}

#[test]
fn a_missing_record_under_nextest_refuses_with_the_remedy() {
    // Under nextest the test cannot prepare, so a miss must fail by name
    // rather than spend the assertion's period on a package-cache query. The
    // message has to name the remedy, because it is the only instruction a
    // reader gets.
    let scratch = tempfile::tempdir().expect("a scratch directory");
    let error = load_or_resolve(scratch.path(), "inputs", true, || {
        panic!("nextest must refuse a cache miss rather than resolving it")
    })
    .expect_err("a cache miss under nextest must be refused");

    let text = format!("{error:#}");
    assert!(
        text.contains("make prepare-nested-fixtures"),
        "the refusal must name the preparation command: {text}"
    );
    assert!(
        text.contains("make prefetch-fixture-deps"),
        "the refusal must also name the fetch a cold cache needs: {text}"
    );
}

#[test]
fn a_missing_record_under_cargo_test_resolves_and_stores_the_graph() -> eyre::Result<()> {
    // Plain `cargo test` is the documented lazy path: a family that has never
    // been prepared may prepare inside the run. The cache must therefore
    // resolve a miss there and leave the record for the timed assertions that
    // follow it.
    let scratch = tempfile::tempdir()?;

    let mut resolutions = 0;
    let admitted = load_or_resolve(scratch.path(), "inputs", false, || {
        resolutions += 1;
        Ok(graph(&["rstest-bdd"]))
    })?;

    assert_eq!(resolutions, 1, "the lazy path must resolve the miss once");
    assert_eq!(
        names(&admitted),
        ["rstest-bdd"],
        "the lazy path must return the graph it resolved"
    );
    let stored = load(scratch.path(), "inputs")?.expect("the lazy resolution must be stored");
    assert_eq!(
        names(&stored),
        ["rstest-bdd"],
        "the record must carry the graph the lazy path resolved"
    );
    Ok(())
}

#[test]
fn a_corrupt_record_is_reported_rather_than_read_as_absent() -> eyre::Result<()> {
    // A file that exists but cannot be parsed is not the same fact as a
    // missing one. Reporting it as absent would silently discard the evidence
    // the record was supposed to carry, so the read error has to survive.
    let scratch = tempfile::tempdir()?;
    std::fs::write(scratch.path().join(GRAPH_FILE), b"not json")?;

    let error = load(scratch.path(), "inputs").expect_err("a corrupt record must be reported");
    let text = format!("{error:#}");
    assert!(
        text.contains("not valid JSON"),
        "the error must name the malformed record: {text}"
    );
    assert!(
        text.contains("make prepare-nested-fixtures"),
        "the error must tell the reader how to replace it: {text}"
    );
    Ok(())
}

#[test]
fn a_record_from_an_older_format_is_a_miss() -> eyre::Result<()> {
    // The format field lets a later change retire an old shape without a
    // migration step: the record is a miss, and the next preparation rewrites
    // it in the current shape.
    let scratch = tempfile::tempdir()?;
    let stale = serde_json::json!({
        "format": 0,
        "inputs": "inputs",
        "closure": ["old"],
        "metadata_json": "{}",
    });
    std::fs::write(scratch.path().join(GRAPH_FILE), serde_json::to_vec(&stale)?)?;

    assert!(
        load(scratch.path(), "inputs")?.is_none(),
        "a record written in an older format must not be admitted"
    );
    Ok(())
}

#[test]
fn cached_metadata_that_does_not_parse_is_reported() -> eyre::Result<()> {
    // The metadata is stored as the bytes Cargo printed rather than as a
    // struct, so a record can be admitted while its evidence is malformed.
    // The parse failure must name the evidence rather than panic or read as
    // an empty graph.
    let scratch = tempfile::tempdir()?;
    store(scratch.path(), "inputs", &graph(&["rstest-bdd"]))?;
    let admitted = load(scratch.path(), "inputs")?.expect("the stored record must load");

    let error = admitted
        .metadata()
        .expect_err("placeholder metadata must not parse as cargo metadata");
    let text = format!("{error:#}");
    assert!(
        text.contains("cached `cargo metadata`"),
        "the error must name the evidence it could not parse: {text}"
    );
    Ok(())
}

#[test]
fn the_metadata_command_carries_the_fixture_environment() -> eyre::Result<()> {
    // The query must resolve the graph the fixture build resolves, so it runs
    // in the build's filtered environment rather than this process's. The
    // command is asserted rather than spawned: the environment it would
    // receive is exactly the question, and no Cargo is needed to answer it.
    let scratch = tempfile::tempdir()?;
    let target = scratch.path().join("target");
    let environment = nested_cargo::env_from_vars(
        vec![
            (
                OsString::from("CARGO_HOME"),
                scratch.path().as_os_str().to_owned(),
            ),
            (
                OsString::from("CARGO_MAKEFLAGS"),
                OsString::from("stale-jobserver"),
            ),
        ],
        Some(&target),
        nested_cargo::ProfileDestination::Caller,
    )?;
    let command = metadata_command(&environment, Path::new("/fixture"));

    assert_eq!(
        command.get_program(),
        OsStr::new(env!("CARGO")),
        "the query must run the Cargo the fixture build runs"
    );
    let variables: BTreeMap<OsString, Option<OsString>> = command
        .get_envs()
        .map(|(key, value)| (key.to_owned(), value.map(OsStr::to_owned)))
        .collect();
    assert_eq!(
        variables.get(OsStr::new("CARGO_HOME")),
        Some(&Some(scratch.path().as_os_str().to_owned())),
        "the fixture's Cargo home must reach the query"
    );
    assert!(
        !variables.contains_key(OsStr::new("CARGO_MAKEFLAGS")),
        "the outer jobserver must be stripped before the query starts"
    );
    assert_eq!(
        variables.get(OsStr::new("CARGO_TARGET_DIR")),
        Some(&Some(target.as_os_str().to_owned())),
        "the query must see the same target root as the fixture build"
    );

    let arguments: Vec<&OsStr> = command.get_args().collect();
    for expected in [
        OsStr::new("metadata"),
        OsStr::new("--locked"),
        OsStr::new("--offline"),
        OsStr::new("--manifest-path"),
    ] {
        assert!(
            arguments.contains(&expected),
            "the query arguments must contain {expected:?}: {arguments:?}"
        );
    }
    let manifest = Path::new("/fixture").join("Cargo.toml");
    assert!(
        arguments
            .iter()
            .any(|argument| Path::new(*argument) == manifest),
        "the query must name the fixture manifest: {arguments:?}"
    );
    Ok(())
}
