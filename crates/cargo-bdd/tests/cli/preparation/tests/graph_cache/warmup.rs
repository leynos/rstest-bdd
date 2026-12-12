//! Production warm-up and timed-reader reuse.
//!
//! These cases drive `load_or_refresh`, the function the Nextest preparation
//! test and every timed reader call. A fake live resolver proves the second
//! warm-up and the timed consumer never spawn a package-resolving Cargo.

use std::time::Duration;

use rstest::rstest;
use rstest_bdd_harness::nested_cargo;

use super::{
    super::{FixtureGraph, load_or_refresh_with},
    graph,
    inputs_with_target,
    names,
    scratch,
};
use crate::preparation::{
    budget::{Budget, Inputs, timed_preparation_with},
    ownership::fixture_graph_from,
    preparation_graph,
};

/// The real family inputs, with the record directory supplied by the case.
///
/// # Errors
///
/// As [`inputs_with_target`] and [`crate::preparation::family_inputs`].
fn scratch_inputs(scratch: &tempfile::TempDir) -> eyre::Result<Inputs> {
    let (environment, _fallback, _) = inputs_with_target(None)?;
    Ok((
        environment,
        scratch.path().to_path_buf(),
        crate::preparation::family_inputs()?,
    ))
}

/// A live resolver that fails the case when a current record was not reused.
fn refuse_resolution(
    _environment: &nested_cargo::NestedCargoEnv,
    _budget: Budget,
) -> eyre::Result<FixtureGraph> {
    panic!("a current record must be admitted without resolving the graph")
}

#[rstest]
fn the_production_warmup_reuses_its_record_for_a_timed_reader(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // The Nextest warm-up and every timed reader call `load_or_refresh`. A
    // cold call publishes the graph under the real family hash; the second
    // warm-up and the timed reader must then admit it with resolution
    // disabled, which is the path the accepted coding plan asks the regression
    // to drive.
    let scratch = scratch?;
    let inputs = scratch_inputs(&scratch)?;
    let budget = Budget::starting_now(Duration::from_secs(60));

    let cold = load_or_refresh_with(&inputs, budget, false, |_, _| Ok(graph(&["rstest-bdd"])))?;
    assert_eq!(
        names(&cold),
        ["rstest-bdd"],
        "the cold warm-up must publish the graph it resolved"
    );
    let warmup = load_or_refresh_with(&inputs, budget, false, refuse_resolution)?;
    assert_eq!(
        names(&warmup),
        ["rstest-bdd"],
        "the second warm-up must reuse the published record"
    );
    let timed = load_or_refresh_with(&inputs, budget, true, refuse_resolution)?;
    assert_eq!(
        names(&timed),
        ["rstest-bdd"],
        "the timed reader must reuse the published record"
    );
    Ok(())
}

#[rstest]
fn the_timed_consumer_reuses_the_record_without_resolving(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // `timed_preparation_with` is the composition every timed CLI test reaches
    // through `ensure_cli_prepared`. Driving it with an acquisition that
    // refuses resolution proves the consumer path reads the record the cold
    // warm-up published, not the loader in isolation.
    let scratch = scratch?;
    let inputs = scratch_inputs(&scratch)?;
    let budget = Budget::starting_now(Duration::from_secs(60));

    let (_described, cold) = timed_preparation_with(inputs.clone(), budget, |inputs, budget| {
        load_or_refresh_with(inputs, budget, false, |_, _| Ok(graph(&["rstest-bdd"])))
    })?;
    assert_eq!(
        names(&cold),
        ["rstest-bdd"],
        "the cold consumer must publish the graph it resolved"
    );

    let (_described, timed) = timed_preparation_with(inputs, budget, |inputs, budget| {
        load_or_refresh_with(inputs, budget, true, refuse_resolution)
    })?;
    assert_eq!(
        names(&timed),
        ["rstest-bdd"],
        "the timed consumer must reuse the published record without resolving"
    );
    Ok(())
}

#[rstest]
fn the_ownership_consumer_admits_the_record_with_no_query_time_left(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // `fixture_graph_from` is the admission half of the function the ownership
    // case runs, so this drives the consumer itself rather than the loader it
    // happens to share with the gate. The deadline is already spent: a hit is
    // still admitted, while a miss is refused before Cargo starts, so only a
    // record read can let either runner decision return a graph.
    let scratch = scratch?;
    let inputs = scratch_inputs(&scratch)?;
    load_or_refresh_with(
        &inputs,
        Budget::starting_now(Duration::from_secs(60)),
        false,
        |_, _| Ok(graph(&["rstest-bdd"])),
    )?;

    let spent = nested_cargo::Deadline::starting_now(Duration::ZERO);
    for under_nextest in [false, true] {
        let reused = fixture_graph_from(&inputs, spent, under_nextest)?;
        assert_eq!(
            names(&reused),
            ["rstest-bdd"],
            "the ownership consumer must read the record with no query budget \
             (under_nextest = {under_nextest})"
        );
    }
    Ok(())
}

#[rstest]
fn the_warmup_admits_the_record_with_no_query_time_left(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // `preparation_graph` is the warm-up's own step inside
    // `nested_fixture_preparation`. Publishing through the seam and then
    // calling it with a spent budget proves the warm-up admits the record it
    // wrote instead of resolving the graph again; a miss is refused before
    // Cargo starts.
    let scratch = scratch?;
    let inputs = scratch_inputs(&scratch)?;
    load_or_refresh_with(
        &inputs,
        Budget::starting_now(Duration::from_secs(60)),
        false,
        |_, _| Ok(graph(&["rstest-bdd"])),
    )?;

    let reused = preparation_graph(&inputs, Budget::starting_now(Duration::ZERO))?;
    assert_eq!(
        names(&reused),
        ["rstest-bdd"],
        "the warm-up must read the record with no query budget"
    );
    Ok(())
}
