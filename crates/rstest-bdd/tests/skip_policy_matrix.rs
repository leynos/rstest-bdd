//! Policy matrix for both non-unwinding skip routes.
//!
//! Every combination of `fail_on_skipped` and `@allow_skipped` must record
//! exactly one skip with the route's reason, report the matching
//! `forced_failure`, panic only for a disallowed skip under the policy, and
//! bypass the exact step set implied by the route.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::atomic::{AtomicUsize, Ordering},
};

use rstest::rstest;
use rstest_bdd::{
    StepResult,
    reporting::{ScenarioRecord, ScenarioStatus, drain as drain_reports},
    skipped,
};
use rstest_bdd_macros::{given, scenario};
use serial_test::serial;

/// Executions of the precondition scenario's steps.
static PRECONDITION_RUNS: AtomicUsize = AtomicUsize::new(0);

/// Executions of the returned-skip scenario's first step.
static RETURNED_FIRST_RUNS: AtomicUsize = AtomicUsize::new(0);

/// Executions of the returned-skip scenario's last step.
static RETURNED_LAST_RUNS: AtomicUsize = AtomicUsize::new(0);

/// Reason used by the precondition route in this matrix.
const PRECONDITION_REASON: &str = "matrix precondition skip";

/// Reason used by the returned-skip route in this matrix.
const RETURNED_REASON: &str = "matrix returned skip";

/// One route and policy combination under test.
#[derive(Clone, Copy)]
struct RouteCase {
    /// Generated scenario to invoke.
    scenario: fn(),
    /// Recorded scenario name used for report and bypass filtering.
    scenario_name: &'static str,
    /// Reason the route must record.
    reason: &'static str,
    /// Whether the scenario carries `@allow_skipped`.
    allow_skipped: bool,
    /// Whether `fail_on_skipped` is enabled for the case.
    fail_on_skipped: bool,
    /// Step patterns that must be recorded as bypassed.
    expected_bypassed: &'static [&'static str],
}

/// A precondition that always rejects the scenario.
fn matrix_precondition() -> Result<(), String> { Err(PRECONDITION_REASON.to_owned()) }

#[given("a matrix precondition step one")]
fn matrix_precondition_one() { PRECONDITION_RUNS.fetch_add(1, Ordering::SeqCst); }

#[given("a matrix precondition step two")]
fn matrix_precondition_two() { PRECONDITION_RUNS.fetch_add(1, Ordering::SeqCst); }

#[given("a matrix returned step one")]
fn matrix_returned_one() { RETURNED_FIRST_RUNS.fetch_add(1, Ordering::SeqCst); }

#[given("a matrix returned skip step")]
fn matrix_returned_skip() -> StepResult<()> { skipped(RETURNED_REASON) }

#[given("a matrix returned step two")]
fn matrix_returned_two() { RETURNED_LAST_RUNS.fetch_add(1, Ordering::SeqCst); }

#[scenario(
    path = "tests/features/skip_policy_matrix.feature",
    name = "tagged precondition",
    skip_unless = matrix_precondition
)]
#[serial(skip_policy_matrix)]
fn tagged_precondition() {}

#[scenario(
    path = "tests/features/skip_policy_matrix.feature",
    name = "untagged precondition",
    skip_unless = matrix_precondition
)]
#[ignore = "the policy matrix drives this scenario with an explicit policy"]
#[serial(skip_policy_matrix)]
fn untagged_precondition() {}

#[scenario(
    path = "tests/features/skip_policy_matrix.feature",
    name = "tagged returned skip"
)]
#[serial(skip_policy_matrix)]
fn tagged_returned_skip() {}

#[scenario(
    path = "tests/features/skip_policy_matrix.feature",
    name = "untagged returned skip"
)]
#[ignore = "the policy matrix drives this scenario with an explicit policy"]
#[serial(skip_policy_matrix)]
fn untagged_returned_skip() {}

/// Override `fail_on_skipped` for one case and restore the ambient policy.
struct PolicyGuard;

impl PolicyGuard {
    fn new(enabled: bool) -> Self {
        // Always override the ambient environment policy: a policy-off case
        // must disable `RSTEST_BDD_FAIL_ON_SKIPPED` as well as a prior case's
        // override.
        rstest_bdd::config::set_fail_on_skipped(enabled);
        Self
    }
}

impl Drop for PolicyGuard {
    fn drop(&mut self) { rstest_bdd::config::clear_fail_on_skipped_override(); }
}

/// Return the sorted bypassed-step patterns recorded for one scenario.
#[cfg(feature = "diagnostics")]
fn bypassed_patterns(scenario_name: &str, reason: &str) -> Vec<String> {
    let Some(dump) = rstest_bdd::dump_registry().ok() else {
        panic!("the registry dump must serialize");
    };
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&dump) else {
        panic!("the registry dump must be valid JSON");
    };
    let Some(bypassed) = parsed
        .get("bypassed_steps")
        .and_then(serde_json::Value::as_array)
    else {
        panic!("bypassed_steps must be an array");
    };
    let mut patterns: Vec<String> = bypassed
        .iter()
        .filter(|entry| {
            entry
                .get("scenario_name")
                .and_then(serde_json::Value::as_str)
                == Some(scenario_name)
                && entry.get("reason").and_then(serde_json::Value::as_str) == Some(reason)
        })
        .filter_map(|entry| {
            entry
                .get("pattern")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        })
        .collect();
    patterns.sort();
    patterns
}

/// Run one case and return whether it panicked and its single skip record.
fn run_case(case: &RouteCase) -> (bool, ScenarioRecord) {
    let _ = drain_reports();
    PRECONDITION_RUNS.store(0, Ordering::SeqCst);
    RETURNED_FIRST_RUNS.store(0, Ordering::SeqCst);
    RETURNED_LAST_RUNS.store(0, Ordering::SeqCst);

    let guard = PolicyGuard::new(case.fail_on_skipped);
    let panicked = catch_unwind(AssertUnwindSafe(case.scenario)).is_err();
    drop(guard);

    let records = drain_reports();
    let [record] = records.as_slice() else {
        panic!(
            "{}: expected exactly one scenario record, got {}",
            case.scenario_name,
            records.len()
        );
    };
    (panicked, record.clone())
}

/// Assert the skip status, reason, tag and forced-failure flags.
fn assert_skip_details(case: &RouteCase, record: &ScenarioRecord) {
    let ScenarioStatus::Skipped(details) = record.status() else {
        panic!(
            "{}: expected a skipped status, got {:?}",
            case.scenario_name,
            record.status()
        );
    };
    assert_eq!(
        details.message(),
        Some(case.reason),
        "{}: the route's reason must survive",
        case.scenario_name,
    );
    assert_eq!(
        details.allow_skipped(),
        case.allow_skipped,
        "{}: the allow_skipped flag must match the tag",
        case.scenario_name,
    );
    let expected_failure = case.fail_on_skipped && !case.allow_skipped;
    assert_eq!(
        details.forced_failure(),
        expected_failure,
        "{}: forced_failure must follow the policy",
        case.scenario_name,
    );
}

/// Assert the exact bypassed set for the case's route.
fn assert_bypassed_set(case: &RouteCase) {
    #[cfg(feature = "diagnostics")]
    {
        let expected: Vec<String> = case
            .expected_bypassed
            .iter()
            .map(|step| (*step).to_owned())
            .collect();
        assert_eq!(
            bypassed_patterns(case.scenario_name, case.reason),
            expected,
            "{}: the bypassed set must match the route",
            case.scenario_name,
        );
    }
    #[cfg(not(feature = "diagnostics"))]
    let _ = case.expected_bypassed;
}

/// Assert which steps executed for the case's route.
fn assert_execution(case: &RouteCase) {
    if case.scenario_name.contains("precondition") {
        assert_eq!(
            PRECONDITION_RUNS.load(Ordering::SeqCst),
            0,
            "{}: a precondition skip must run no step",
            case.scenario_name,
        );
        return;
    }
    assert_eq!(
        RETURNED_FIRST_RUNS.load(Ordering::SeqCst),
        1,
        "{}: the step before the skip must run",
        case.scenario_name,
    );
    assert_eq!(
        RETURNED_LAST_RUNS.load(Ordering::SeqCst),
        0,
        "{}: the step after the skip must not run",
        case.scenario_name,
    );
}

const PRECONDITION_OFF_UNTAGGED: RouteCase = RouteCase {
    scenario: untagged_precondition,
    scenario_name: "untagged precondition",
    reason: PRECONDITION_REASON,
    allow_skipped: false,
    fail_on_skipped: false,
    expected_bypassed: &[
        "a matrix precondition step one",
        "a matrix precondition step two",
    ],
};
const PRECONDITION_OFF_TAGGED: RouteCase = RouteCase {
    scenario: tagged_precondition,
    scenario_name: "tagged precondition",
    reason: PRECONDITION_REASON,
    allow_skipped: true,
    fail_on_skipped: false,
    expected_bypassed: &[
        "a matrix precondition step one",
        "a matrix precondition step two",
    ],
};
const PRECONDITION_ON_UNTAGGED: RouteCase = RouteCase {
    scenario: untagged_precondition,
    scenario_name: "untagged precondition",
    reason: PRECONDITION_REASON,
    allow_skipped: false,
    fail_on_skipped: true,
    expected_bypassed: &[
        "a matrix precondition step one",
        "a matrix precondition step two",
    ],
};
const PRECONDITION_ON_TAGGED: RouteCase = RouteCase {
    scenario: tagged_precondition,
    scenario_name: "tagged precondition",
    reason: PRECONDITION_REASON,
    allow_skipped: true,
    fail_on_skipped: true,
    expected_bypassed: &[
        "a matrix precondition step one",
        "a matrix precondition step two",
    ],
};
const RETURNED_OFF_UNTAGGED: RouteCase = RouteCase {
    scenario: untagged_returned_skip,
    scenario_name: "untagged returned skip",
    reason: RETURNED_REASON,
    allow_skipped: false,
    fail_on_skipped: false,
    expected_bypassed: &["a matrix returned step two"],
};
const RETURNED_OFF_TAGGED: RouteCase = RouteCase {
    scenario: tagged_returned_skip,
    scenario_name: "tagged returned skip",
    reason: RETURNED_REASON,
    allow_skipped: true,
    fail_on_skipped: false,
    expected_bypassed: &["a matrix returned step two"],
};
const RETURNED_ON_UNTAGGED: RouteCase = RouteCase {
    scenario: untagged_returned_skip,
    scenario_name: "untagged returned skip",
    reason: RETURNED_REASON,
    allow_skipped: false,
    fail_on_skipped: true,
    expected_bypassed: &["a matrix returned step two"],
};
const RETURNED_ON_TAGGED: RouteCase = RouteCase {
    scenario: tagged_returned_skip,
    scenario_name: "tagged returned skip",
    reason: RETURNED_REASON,
    allow_skipped: true,
    fail_on_skipped: true,
    expected_bypassed: &["a matrix returned step two"],
};

/// Both routes obey every `fail_on_skipped` and `@allow_skipped` combination.
#[rstest]
#[case::precondition_policy_off_untagged(PRECONDITION_OFF_UNTAGGED)]
#[case::precondition_policy_off_tagged(PRECONDITION_OFF_TAGGED)]
#[case::precondition_policy_on_untagged(PRECONDITION_ON_UNTAGGED)]
#[case::precondition_policy_on_tagged(PRECONDITION_ON_TAGGED)]
#[case::returned_policy_off_untagged(RETURNED_OFF_UNTAGGED)]
#[case::returned_policy_off_tagged(RETURNED_OFF_TAGGED)]
#[case::returned_policy_on_untagged(RETURNED_ON_UNTAGGED)]
#[case::returned_policy_on_tagged(RETURNED_ON_TAGGED)]
#[serial(skip_policy_matrix)]
fn skip_policy_matrix(#[case] case: RouteCase) {
    let (panicked, record) = run_case(&case);
    assert_skip_details(&case, &record);
    assert_bypassed_set(&case);
    assert_eq!(
        panicked,
        case.fail_on_skipped && !case.allow_skipped,
        "{}: only a forced failure may panic",
        case.scenario_name,
    );
    assert_execution(&case);
}
