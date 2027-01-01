//! Differential checks for harness-run scenarios.
//!
//! A harness receives the scenario metadata and a runner it drives itself. The
//! two harnesses here drive the same lowered scenario two ways: the blocking
//! one runs the body to completion on the calling thread, and the awaiting one
//! polls the body as a future on a single-threaded executor it owns. Both must
//! produce the record and action log the oracle predicts.

use std::{
    future::Future,
    panic::catch_unwind,
    pin::pin,
    sync::Mutex,
    task::{Context as TaskContext, Poll, Waker},
};

use rstest_bdd::reporting::{ScenarioStatus, drain};
use rstest_bdd_harness::{HarnessAdapter, HarnessError, StdScenarioRunRequest};
use serial_test::serial;

use super::{
    cases::{VALUE_PLAN, describe, run_case},
    oracle::RunFacts,
    oracle_text,
    props::assert_log,
    sequence::Arrangement,
    steps::{self, FEATURE_PATH, snapshot_log},
};
use crate::oracle_suite::DifferentialOracleHarness;

/// What one harness invocation handed its body.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Handed {
    /// The feature the harness was told about.
    feature_path: String,
    /// The scenario name.
    scenario_name: String,
    /// The scenario's declared line.
    scenario_line: u32,
    /// The tags the harness was given.
    tags: Vec<String>,
    /// Whether the runner was polled as a future.
    polled_as_future: bool,
}

static HANDED: Mutex<Vec<Handed>> = Mutex::new(Vec::new());

/// Read what the harnesses recorded since the last clear.
fn handed() -> Vec<Handed> {
    HANDED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// Clear the harness record.
fn clear_handed() {
    HANDED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();
}

/// Record one harness invocation's metadata.
fn record_handed(request: &StdScenarioRunRequest<'_, impl Sized>, polled_as_future: bool) {
    let metadata = request.metadata();
    HANDED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(Handed {
            feature_path: metadata.feature_path().to_owned(),
            scenario_name: metadata.scenario_name().to_owned(),
            scenario_line: metadata.scenario_line(),
            tags: metadata.tags().to_vec(),
            polled_as_future,
        });
}

/// A harness that runs the body to completion on the calling thread.
#[derive(Default)]
struct BlockingHarness;

impl HarnessAdapter for BlockingHarness {
    type Context = ();

    fn run<T>(&self, request: StdScenarioRunRequest<'_, T>) -> Result<T, HarnessError> {
        record_handed(&request, false);
        Ok(request.run_without_context())
    }
}

/// A harness that polls the body as a future on its own single-threaded stack.
///
/// The body never suspends, so the first poll completes; a body that did
/// suspend would spin here, which the prompt completion of the predicted plan
/// rules out.
#[derive(Default)]
struct AwaitingHarness;

impl HarnessAdapter for AwaitingHarness {
    type Context = ();

    fn run<T>(&self, request: StdScenarioRunRequest<'_, T>) -> Result<T, HarnessError> {
        record_handed(&request, true);
        let mut future = pin!(request.into_parts().1.run_async(()));
        let waker = Waker::noop();
        let mut context = TaskContext::from_waker(waker);
        let Some(value) = poll_until_ready(future.as_mut(), &mut context) else {
            panic!("the differential scenario must complete without suspending");
        };
        Ok(value)
    }
}

/// Poll one future to completion, returning the value it produced.
fn poll_until_ready<T>(
    mut future: std::pin::Pin<&mut impl Future<Output = T>>,
    context: &mut TaskContext<'_>,
) -> Option<T> {
    for _ in 0..64 {
        if let Poll::Ready(value) = future.as_mut().poll(context) {
            return Some(value);
        }
    }
    None
}

/// A harness whose initialization always fails.
#[derive(Default)]
struct RefusingHarness;

impl HarnessAdapter for RefusingHarness {
    type Context = ();

    fn run<T>(&self, _request: StdScenarioRunRequest<'_, T>) -> Result<T, HarnessError> {
        Err(HarnessError::RuntimeBuildFailed(std::io::Error::other(
            "differential harness refused to initialize",
        )))
    }
}

#[rstest_bdd_macros::scenario(
    path = "tests/features/macro_differential/vocabulary.feature",
    name = "Regular passing scenario with a value return",
    harness = BlockingHarness,
    attributes = []
)]
fn value_scenario_blocking_harness() {}

#[rstest_bdd_macros::scenario(
    path = "tests/features/macro_differential/vocabulary.feature",
    name = "Regular passing scenario with a value return",
    harness = AwaitingHarness,
    attributes = []
)]
fn value_scenario_awaiting_harness() {}

#[rstest_bdd_macros::scenario(
    path = "tests/features/macro_differential/vocabulary.feature",
    name = "Regular passing scenario with a value return",
    harness = RefusingHarness,
    attributes = []
)]
fn value_scenario_refusing_harness() {}

/// The `#[scenario]` outline rows compared with the oracle by the harness.
///
/// `#[scenario]` generates one rstest case per Examples row; the harness runs
/// inside each case and checks that row's action log against the oracle
/// prediction, matching the comparison the `scenarios!` oracle suite performs.
#[rstest_bdd_macros::scenario(
    path = "tests/features/macro_differential/vocabulary.feature",
    name = "Outline rows substitute <row>",
    harness = DifferentialOracleHarness
)]
fn outline_rows_under_the_oracle_harness(row: &'static str) { let _ = row; }

/// Run a harnessed value scenario and compare record, log and metadata.
fn check_harnessed(run: fn(), polled_as_future: bool) {
    clear_handed();
    let (panicked, record) = run_case(
        run,
        "Regular passing scenario with a value return",
        false,
        Some(7),
    );
    assert!(!panicked, "the value scenario must pass under the harness");
    let expected = oracle_text::predict_text_steps(
        &describe(VALUE_PLAN),
        RunFacts {
            arrangement: Arrangement::NoProbe,
            scenario_line: None,
            allow_skipped: false,
            fail_on_skipped: false,
        },
    );
    assert_eq!(
        snapshot_log(),
        ["given", "returned:7"],
        "the harness must run the body exactly once",
    );
    assert_log(&expected, &snapshot_log());
    assert_eq!(
        record.status(),
        &ScenarioStatus::Passed,
        "the record must be a pass"
    );
    let seen = handed();
    assert_eq!(seen.len(), 1, "the harness must run exactly once");
    let Some(entry) = seen.first() else {
        return;
    };
    assert_eq!(
        entry.scenario_name, "Regular passing scenario with a value return",
        "the harness must see the scenario name"
    );
    assert_eq!(
        entry.feature_path, FEATURE_PATH,
        "the harness must see the feature path"
    );
    assert_eq!(
        entry.scenario_line, 3,
        "the harness must see the scenario line"
    );
    assert_eq!(
        entry.polled_as_future, polled_as_future,
        "the harness must report how it drove the body"
    );
}

/// The value scenario under a blocking harness agrees with the oracle.
#[test]
#[serial(differential)]
fn the_value_scenario_under_a_blocking_harness_matches_the_oracle() {
    check_harnessed(value_scenario_blocking_harness, false);
}

/// The value scenario under an awaiting harness agrees with the oracle.
#[test]
#[serial(differential)]
fn the_value_scenario_under_an_awaiting_harness_matches_the_oracle() {
    check_harnessed(value_scenario_awaiting_harness, true);
}

/// A harness failing to initialize surfaces its error and runs no step.
#[test]
#[serial(differential)]
fn a_refusing_harness_runs_no_step_and_publishes_no_record() {
    clear_handed();
    let _ = drain();
    steps::replace_log(&[]);
    let panicked = catch_unwind(value_scenario_refusing_harness).is_err();
    let published_for_refusal = {
        let after = drain();
        let mut names: Vec<String> = after
            .iter()
            .filter(|record| {
                record.scenario_name() == "Regular passing scenario with a value return"
            })
            .map(|record| record.scenario_name().to_owned())
            .collect();
        names.dedup();
        names
    };
    assert!(panicked, "a harness initialization failure must panic");
    assert!(
        snapshot_log().is_empty(),
        "no step may run when the harness fails to initialize",
    );
    assert!(
        published_for_refusal.is_empty(),
        "no report for the refused scenario may be published; got {published_for_refusal:?}",
    );
}
