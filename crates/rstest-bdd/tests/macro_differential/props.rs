//! The macro differential checks, one per generated scenario shape.
//!
//! Each check describes the scenario the feature declares as a plan of step
//! kinds and coordinates, lets the reference interpreter predict what running
//! it must produce, then invokes the macro's callable binding and compares the
//! published record, the action log the handlers wrote, the diagnostics
//! registry's bypass entries, and the runner outcome for the same plan with
//! that prediction. The `scenarios!` suites and the outline rows run as
//! generated tests in the same binary; their presence in the suite is the
//! evidence that the macro-form path also executes the vocabulary.

use rstest::rstest;
use rstest_bdd::reporting::{ScenarioRecord, ScenarioStatus};
use serial_test::serial;

use super::{
    cases::{
        ALLOWED_SKIP_PLAN,
        FAILING_PLAN,
        PlanRow,
        RULE_PLAN,
        UNATTRIBUTED_SKIP_PLAN,
        VALUE_PLAN,
        describe,
        run_case,
    },
    macros,
    oracle::{Expected, ExpectedFold, RunFacts},
    oracle_text::{self, TextStep},
    sequence::Arrangement,
    steps::{
        ALLOWED_SKIP_MESSAGE,
        FEATURE_PATH,
        POLICY_FEATURE_PATH,
        UNATTRIBUTED_SKIP_MESSAGE,
        snapshot_log,
    },
};

/// How one macro differential case differs from the oracle's defaults: the
/// feature document it belongs to, the policy it runs under, and the skip
/// message its own skip step supplies.
struct CaseShape<'a> {
    /// The policy and plan-wide facts every case starts from.
    facts: RunFacts,
    /// The feature document the record must name.
    feature_path: &'a str,
    /// The scenario's own skip reason, when its skip step supplies one.
    skip_message: Option<&'a str>,
}

impl<'a> CaseShape<'a> {
    /// The facts of a passing case in `feature_path` with no custom skip.
    const fn plain(feature_path: &'a str) -> Self {
        Self {
            facts: RunFacts {
                arrangement: Arrangement::NoProbe,
                scenario_line: None,
                allow_skipped: false,
                fail_on_skipped: false,
            },
            feature_path,
            skip_message: None,
        }
    }
}

/// Predict a run; `skip_message` replaces the oracle's single skip reason
/// with the message the scenario's own skip step supplies.
fn predict(steps: &[TextStep], shape: &CaseShape<'_>) -> Expected {
    let mut expected = oracle_text::predict_text_steps(steps, shape.facts);
    rewrite_path(&mut expected.scenario_path, shape.feature_path);
    if let Some(failure) = expected.failure.as_mut() {
        rewrite_path(&mut failure.scenario_path, shape.feature_path);
    }
    if let ExpectedFold::Fail(failure) = &mut expected.fold {
        rewrite_path(&mut failure.scenario_path, shape.feature_path);
    }
    if let Some(message) = shape.skip_message {
        apply_skip_message(&mut expected, message);
    }
    expected
}

/// Point one predicted scenario path at the case's feature document.
fn rewrite_path(path: &mut String, feature_path: &str) { feature_path.clone_into(path); }

/// Replace the oracle's default skip reason with the case's own message.
fn apply_skip_message(expected: &mut Expected, message: &str) {
    if let Some(skip) = expected.skip.as_mut() {
        skip.message = Some(message.to_owned());
    }
    for record in &mut expected.steps {
        if record.status == rstest_bdd::runner::StepStatus::Skipped {
            record.skip_message = Some(message.to_owned());
        }
    }
}

/// Compare the handlers' actual log against the handlers the oracle ran.
pub(super) fn assert_log(expected: &Expected, actual: &[String]) {
    let predicted: Vec<String> = expected
        .steps
        .iter()
        .filter(|record| expected.executed.contains(&record.index))
        .filter_map(|record| super::steps::logged_event(&record.text))
        .collect();
    assert!(
        !actual.is_empty() || predicted.is_empty(),
        "the handlers wrote no events at all; prediction: {predicted:?}",
    );
    assert_eq!(
        actual,
        predicted.as_slice(),
        "the handlers that logged must be exactly the ones the oracle says ran",
    );
}

/// Compare a published record with the oracle's folded outcome.
pub(super) fn assert_record(expected: &Expected, record: &ScenarioRecord, name: &str) {
    assert_eq!(
        record.scenario_name(),
        name,
        "the record must name the scenario"
    );
    let feature = match name {
        "A failing step stops the scenario"
        | "An unattributed skip obeys the fail_on_skipped policy"
        | "A permitted skip stops the scenario" => POLICY_FEATURE_PATH,
        _ => FEATURE_PATH,
    };
    assert_eq!(
        record.feature_path(),
        feature,
        "the record must name the feature"
    );
    match (record.status(), &expected.fold) {
        (ScenarioStatus::Passed, ExpectedFold::Pass) => {}
        (ScenarioStatus::Skipped(details), ExpectedFold::Pass | ExpectedFold::Fail(_)) => {
            let Some(skip) = expected.skip.as_ref() else {
                panic!("{name}: the oracle predicted no skip for a skipped record");
            };
            assert_eq!(
                details.message(),
                skip.message.as_deref(),
                "{name}: the skip reason must survive"
            );
            assert_eq!(
                details.forced_failure(),
                skip.forced_failure,
                "{name}: the forced flag must follow the policy"
            );
            assert!(
                !skip.forced_failure || matches!(expected.fold, ExpectedFold::Fail(_)),
                "{name}: a forced-failure skip must fold to a failure",
            );
        }
        (ScenarioStatus::Failed(details), ExpectedFold::Fail(failure)) => {
            let kind = failure
                .kind
                .unwrap_or(rstest_bdd::runner::FailureKind::Other);
            assert_eq!(
                details.kind(),
                kind,
                "{name}: the failure kind must follow the oracle"
            );
            assert_eq!(
                details.scenario_path(),
                Some(failure.scenario_path.as_str()),
                "{name}: the failure must name the scenario document"
            );
        }
        (status, fold) => {
            panic!("{name}: record status {status:?} disagrees with the predicted fold {fold:?}")
        }
    }
}

/// Run the described value scenario and compare every observation.
#[test]
#[serial(differential)]
fn the_value_scenario_matches_the_oracle() {
    let plan = describe(VALUE_PLAN);
    let expected = predict(&plan, &CaseShape::plain(FEATURE_PATH));
    let (panicked, record) = run_case(
        macros::regular::VALUE,
        "Regular passing scenario with a value return",
        false,
        Some(7),
    );
    assert!(!panicked, "the value scenario must not panic");
    assert_log(&expected, &snapshot_log());
    assert_record(
        &expected,
        &record,
        "Regular passing scenario with a value return",
    );
    assert_eq!(
        snapshot_log(),
        ["given", "returned:7"],
        "the value-returning handler must log after the preceding step",
    );
}

/// The rule scenario runs its rule background before its scenario steps.
#[test]
#[serial(differential)]
fn the_rule_scenario_matches_the_oracle() {
    let plan = describe(RULE_PLAN);
    let expected = predict(&plan, &CaseShape::plain(FEATURE_PATH));
    let (panicked, record) = run_case(
        macros::regular::RULE,
        "Rule background precedes its scenario steps",
        false,
        None,
    );
    assert!(!panicked, "the rule scenario must not panic");
    assert_eq!(
        snapshot_log(),
        ["ruled"],
        "the rule background must run before the scenario's own steps",
    );
    assert_log(&expected, &snapshot_log());
    assert_record(
        &expected,
        &record,
        "Rule background precedes its scenario steps",
    );
    assert_eq!(
        expected.steps.len(),
        3,
        "the rule background has two steps and the scenario one"
    );
}

/// A failing scenario stops at its failing step and folds to a failure.
#[test]
#[serial(differential)]
fn the_failing_scenario_matches_the_oracle() {
    let plan = describe(FAILING_PLAN);
    let expected = predict(&plan, &CaseShape::plain(POLICY_FEATURE_PATH));
    let (panicked, record) = run_case(
        macros::failing::RUN,
        "A failing step stops the scenario",
        false,
        None,
    );
    assert!(panicked, "a failing scenario must panic the generated test");
    assert_eq!(
        snapshot_log(),
        ["before-failure", "fail"],
        "the step after the failure must not run",
    );
    assert_log(&expected, &snapshot_log());
    assert_record(&expected, &record, "A failing step stops the scenario");
    assert_eq!(
        expected.failure.as_ref().map(|f| f.site),
        Some(rstest_bdd::runner::FailureSite::Step(2)),
    );
}

/// One skip scenario's shared data: the plan builder, the callable binding,
/// the scenario name, whether the plan permits the skip, the skip reason, the
/// log up to the skip, and whether the skip is permitted under any policy.
type SkipRow = (
    &'static [PlanRow],
    fn(),
    &'static str,
    bool,
    &'static str,
    &'static [&'static str],
    bool,
);

/// The permitted skip scenario's row.
const PERMITTED_SKIP: SkipRow = (
    ALLOWED_SKIP_PLAN,
    macros::regular::ALLOWED_SKIP,
    "A permitted skip stops the scenario",
    true,
    ALLOWED_SKIP_MESSAGE,
    &["before-skip", "allowed-skip"],
    true,
);

/// The unattributed skip scenario's row.
const UNATTRIBUTED_SKIP: SkipRow = (
    UNATTRIBUTED_SKIP_PLAN,
    macros::unattributed_skip::RUN,
    "An unattributed skip obeys the fail_on_skipped policy",
    false,
    UNATTRIBUTED_SKIP_MESSAGE,
    &["before-skip", "skip"],
    false,
);

/// A skipped scenario logs its steps up to the skip and nothing after it.
fn assert_skip_stops_log(expected_log: &[&str]) {
    let actual = snapshot_log();
    assert_eq!(
        actual, expected_log,
        "the logged steps must stop before the skipped step"
    );
}

/// Every skip scenario agrees with the oracle under both `fail_on_skipped`
/// directions; an `@allow_skipped` plan never panics, an unattributed skip
/// panics exactly when policy forces it.
#[rstest]
#[case::permitted_skip_policy_off(PERMITTED_SKIP, false)]
#[case::permitted_skip_policy_on(PERMITTED_SKIP, true)]
#[case::unattributed_skip_policy_off(UNATTRIBUTED_SKIP, false)]
#[case::unattributed_skip_policy_on(UNATTRIBUTED_SKIP, true)]
#[serial(differential)]
fn the_skip_scenarios_match_the_oracle(#[case] row: SkipRow, #[case] fail_on_skipped: bool) {
    let (plan_rows, run, name, allow_skipped, message, log, always_permitted) = row;
    let shape = CaseShape {
        facts: RunFacts {
            allow_skipped,
            fail_on_skipped,
            ..CaseShape::plain(POLICY_FEATURE_PATH).facts
        },
        skip_message: Some(message),
        ..CaseShape::plain(POLICY_FEATURE_PATH)
    };
    let expected = predict(&describe(plan_rows), &shape);
    let (panicked, record) = run_case(run, name, fail_on_skipped, None);
    let should_panic = fail_on_skipped && !always_permitted;
    assert_eq!(
        panicked, should_panic,
        "{name}: the skip must panic exactly when policy forces it (fail_on_skipped={fail_on_skipped})",
    );
    assert_skip_stops_log(log);
    assert_log(&expected, &snapshot_log());
    assert_record(&expected, &record, name);
}
