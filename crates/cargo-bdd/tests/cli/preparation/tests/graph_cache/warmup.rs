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
use crate::preparation::budget::Budget;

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
    let (environment, _fallback, _) = inputs_with_target(None)?;
    let inputs = (
        environment,
        scratch.path().to_path_buf(),
        crate::preparation::family_inputs()?,
    );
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
