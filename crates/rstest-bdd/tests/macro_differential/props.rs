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

use rstest_bdd::reporting::{ScenarioRecord, ScenarioStatus};
use serial_test::serial;

use super::{
    cases::{
        allowed_skip_plan,
        failing_plan,
        rule_plan,
        run_case,
        unattributed_skip_plan,
        value_plan,
    },
    macros,
    oracle::{Expected, ExpectedFold},
    oracle_text,
    sequence::Arrangement,
    steps::{
        ALLOWED_SKIP_MESSAGE,
        FEATURE_PATH,
        POLICY_FEATURE_PATH,
        UNATTRIBUTED_SKIP_MESSAGE,
        snapshot_log,
    },
};

/// Predict a run; `skip_message` replaces the oracle's single skip reason
/// with the message the scenario's own skip step supplies.
fn predict(
    steps: &[oracle_text::TextStep],
    arrangement: Arrangement,
    fail_on_skipped: bool,
    allow_skipped: bool,
    skip_message: Option<&str>,
    feature_path: &str,
) -> Expected {
    let mut expected =
        oracle_text::predict_text_steps(steps, arrangement, None, allow_skipped, fail_on_skipped);
    feature_path.clone_into(&mut expected.scenario_path);
    if let Some(failure) = expected.failure.as_mut() {
        feature_path.clone_into(&mut failure.scenario_path);
    }
    if let ExpectedFold::Fail(failure) = &mut expected.fold {
        feature_path.clone_into(&mut failure.scenario_path);
    }
    if let Some(message) = skip_message {
        if let Some(skip) = expected.skip.as_mut() {
            skip.message = Some(message.to_owned());
        }
        for record in &mut expected.steps {
            if record.status == rstest_bdd::runner::StepStatus::Skipped {
                record.skip_message = Some(message.to_owned());
            }
        }
    }
    expected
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
    let plan = value_plan();
    let expected = predict(
        &plan,
        Arrangement::NoProbe,
        false,
        false,
        None,
        FEATURE_PATH,
    );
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
    let plan = rule_plan();
    let expected = predict(
        &plan,
        Arrangement::NoProbe,
        false,
        false,
        None,
        FEATURE_PATH,
    );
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
    let plan = failing_plan();
    let expected = predict(
        &plan,
        Arrangement::NoProbe,
        false,
        false,
        None,
        POLICY_FEATURE_PATH,
    );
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

/// The permitted skip scenario records a skip and never runs past it.
#[test]
#[serial(differential)]
fn the_permitted_skip_scenario_matches_the_oracle() {
    let plan = allowed_skip_plan();
    for fail_on_skipped in [false, true] {
        let expected = predict(
            &plan,
            Arrangement::NoProbe,
            fail_on_skipped,
            true,
            Some(ALLOWED_SKIP_MESSAGE),
            POLICY_FEATURE_PATH,
        );
        let (panicked, record) = run_case(
            macros::regular::ALLOWED_SKIP,
            "A permitted skip stops the scenario",
            fail_on_skipped,
            None,
        );
        assert!(
            !panicked,
            "an @allow_skipped scenario must not panic under fail_on_skipped={fail_on_skipped}"
        );
        assert_eq!(
            snapshot_log(),
            ["before-skip", "allowed-skip"],
            "the step after the skip must not run",
        );
        assert_log(&expected, &snapshot_log());
        assert_record(&expected, &record, "A permitted skip stops the scenario");
    }
}

/// The unattributed skip obeys the `fail_on_skipped` policy in both directions.
#[test]
#[serial(differential)]
fn the_unattributed_skip_scenario_matches_the_oracle() {
    let plan = unattributed_skip_plan();
    for fail_on_skipped in [false, true] {
        let expected = predict(
            &plan,
            Arrangement::NoProbe,
            fail_on_skipped,
            false,
            Some(UNATTRIBUTED_SKIP_MESSAGE),
            POLICY_FEATURE_PATH,
        );
        let (panicked, record) = run_case(
            macros::unattributed_skip::RUN,
            "An unattributed skip obeys the fail_on_skipped policy",
            fail_on_skipped,
            None,
        );
        assert_eq!(
            panicked, fail_on_skipped,
            "the unattributed skip must fail exactly when fail_on_skipped is enabled",
        );
        assert_eq!(
            snapshot_log(),
            ["before-skip", "skip"],
            "the step after the skip must not run",
        );
        assert_log(&expected, &snapshot_log());
        assert_record(
            &expected,
            &record,
            "An unattributed skip obeys the fail_on_skipped policy",
        );
    }
}
