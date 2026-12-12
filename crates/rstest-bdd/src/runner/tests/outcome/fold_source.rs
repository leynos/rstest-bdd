//! SRC-3 and SRC-4: the terminal location and the scenario identity survive
//! the canonical fold.
//!
//! Every outcome here is built through the crate-private constructors, so the
//! test states exactly which copy of a location it gave to which value. That is
//! what lets the disagreement row below pin which copy
//! [`ScenarioOutcome::terminal_source`] reports: the failure's own, never the
//! step record's and never the error's.

use crate::runner::{
    FailureSite,
    ScenarioFailure,
    ScenarioIdentity,
    ScenarioOutcome,
    ScenarioOutcomeParts,
    ScenarioSkip,
    ScenarioStatus,
    SkipPolicyRecord,
    SkipRecord,
    SourceLocation,
    SourcePath,
    StepOutcome,
    test_invocation,
};

/// The document every value in this file names unless a row says otherwise.
const PATH: &str = "notes/fold.md";

/// A step document deliberately distinct from [`PATH`].
///
/// A frontend may locate a step in one document while the scenario identity
/// names another — a structured spec importing a prose plan, for example. The
/// accessors have to keep them apart, so a row below builds exactly that
/// split; a `scenario_path()` that returned the step's path would pass every
/// row where the two agree.
const STEP_PATH: &str = "spec/fold-steps.toml";

/// The scenario identity every outcome carries.
fn identity() -> ScenarioIdentity { ScenarioIdentity::new(SourcePath::Static(PATH), Some(41)) }

/// A location at `line` with no column.
fn at(line: u32) -> SourceLocation { SourceLocation::new_static(PATH, line, None) }

/// A step record that failed at `source`.
fn failed_step(source: Option<&SourceLocation>) -> StepOutcome {
    StepOutcome::failed(
        0,
        &test_invocation(crate::StepKeyword::Given, "an undefined step", source),
        crate::execution::ExecutionError::StepNotFound {
            index: 0,
            keyword: crate::StepKeyword::Given,
            text: "an undefined step".to_owned(),
            feature_path: PATH.to_owned(),
            scenario_name: "fold".to_owned(),
        },
    )
}

/// The record of the skipping invocation, written at `source`.
fn skipped_step(source: Option<&SourceLocation>) -> StepOutcome {
    StepOutcome::skipped(
        0,
        &test_invocation(crate::StepKeyword::Given, "a pending step", source),
        Some("later".to_owned()),
    )
}

/// A skip record whose skipping step was written at `source`.
fn skip_record(source: Option<SourceLocation>) -> ScenarioSkip {
    ScenarioSkip::new(
        0,
        SkipRecord {
            message: Some("later".to_owned()),
            source,
        },
        SkipPolicyRecord {
            allow_skipped: false,
            forced_failure: true,
        },
    )
}

/// A folded step failure keeps the location and the document (SRC-4).
#[test]
fn a_folded_step_failure_keeps_its_location_and_identity() {
    let source = at(7);
    let error = crate::execution::ExecutionError::StepNotFound {
        index: 0,
        keyword: crate::StepKeyword::Given,
        text: "an undefined step".to_owned(),
        feature_path: PATH.to_owned(),
        scenario_name: "fold".to_owned(),
    };
    let failure = ScenarioFailure::step(identity(), 0, error.clone(), Some(source.clone()));
    let outcome = ScenarioOutcome::new(ScenarioOutcomeParts {
        status: ScenarioStatus::Failed,
        steps: vec![failed_step(Some(&source))],
        skip: None,
        failure: Some(failure),
        scenario: identity(),
    });

    let Err(folded) = outcome.into_harness_result() else {
        panic!("a failing step must fold to a failure");
    };
    assert_eq!(
        folded.site(),
        FailureSite::Step(0),
        "the fold must site the failure at the failing step",
    );
    assert_eq!(
        folded.error(),
        Some(&error),
        "the payload is moved, not rebuilt"
    );
    assert_eq!(
        folded.step_source(),
        Some(&source),
        "the failing invocation's location survives the fold",
    );
    assert_eq!(
        folded.scenario_path(),
        PATH,
        "the fold must keep the scenario's document",
    );
    assert_eq!(
        folded.scenario_line(),
        Some(41),
        "the fold must keep the scenario line",
    );
}

/// A folded forced skip keeps both the location and the skip record (SRC-4).
#[test]
fn a_folded_forced_skip_keeps_its_location_and_skip() {
    let source = at(9);
    let skip = skip_record(Some(source.clone()));
    let outcome = ScenarioOutcome::new(ScenarioOutcomeParts {
        status: ScenarioStatus::Skipped,
        steps: vec![skipped_step(Some(&source))],
        skip: Some(skip),
        failure: None,
        scenario: identity(),
    });

    let Err(folded) = outcome.into_harness_result() else {
        panic!("a forced skip must fold to a failure");
    };
    assert_eq!(
        folded.site(),
        FailureSite::ForcedSkip(0),
        "the fold must site the failure at the skipping step",
    );
    assert_eq!(
        folded.skip().map(ScenarioSkip::at),
        Some(0),
        "the whole skip record is carried",
    );
    assert_eq!(
        folded.step_source(),
        Some(&source),
        "the skipping invocation's location survives the fold",
    );
    assert_eq!(
        folded.error(),
        None,
        "a forced-skip failure carries no step error",
    );
    assert_eq!(
        folded.scenario_path(),
        PATH,
        "the fold must keep the scenario's document",
    );
}

/// A folded empty plan names its document and has no step location (SRC-4).
#[test]
fn a_folded_empty_plan_names_its_document() {
    let outcome = ScenarioOutcome::new(ScenarioOutcomeParts {
        status: ScenarioStatus::Passed,
        steps: Vec::new(),
        skip: None,
        failure: None,
        scenario: ScenarioIdentity::new(SourcePath::Static(PATH), Some(30)),
    });

    let Err(folded) = outcome.into_harness_result() else {
        panic!("an empty plan must fold to a failure");
    };
    assert_eq!(
        folded.site(),
        FailureSite::EmptyPlan,
        "the fold must site the failure at the empty plan",
    );
    assert_eq!(
        folded.step_source(),
        None,
        "there is no invocation to locate"
    );
    assert_eq!(
        folded.scenario_path(),
        PATH,
        "the fold must keep the scenario's document",
    );
    assert_eq!(
        folded.scenario_line(),
        Some(30),
        "the fold must keep the scenario line",
    );
}

/// A permitted skip folds to `Ok`, and its location is still on the outcome.
#[test]
fn a_permitted_skip_folds_to_ok() {
    let source = at(11);
    let skip = ScenarioSkip::new(
        0,
        SkipRecord {
            message: None,
            source: Some(source.clone()),
        },
        SkipPolicyRecord {
            allow_skipped: true,
            forced_failure: false,
        },
    );
    let outcome = ScenarioOutcome::new(ScenarioOutcomeParts {
        status: ScenarioStatus::Skipped,
        steps: vec![skipped_step(Some(&source))],
        skip: Some(skip),
        failure: None,
        scenario: identity(),
    });

    assert_eq!(
        outcome.terminal_source(),
        Some(&source),
        "the permitted skip still reports the skipping step's location",
    );
    assert_eq!(
        outcome.into_harness_result(),
        Ok(()),
        "a permitted skip must fold to a clean pass",
    );
}

/// Which copy of a location `terminal_source` reports (SRC-3).
///
/// The record and the failure hold different locations. The accessor reports
/// the failure's copy, because that is the value the fold moves and the value
/// [`ScenarioFailure::step_source`] returns; reading the record instead would
/// give a caller two different answers for one failure.
#[test]
fn the_terminal_source_reads_the_failures_copy() {
    let record_source = at(7);
    let failure_source = at(8);
    let error = crate::execution::ExecutionError::StepNotFound {
        index: 0,
        keyword: crate::StepKeyword::Given,
        text: "an undefined step".to_owned(),
        feature_path: PATH.to_owned(),
        scenario_name: "fold".to_owned(),
    };
    let outcome = ScenarioOutcome::new(ScenarioOutcomeParts {
        status: ScenarioStatus::Failed,
        steps: vec![failed_step(Some(&record_source))],
        skip: None,
        failure: Some(ScenarioFailure::step(
            identity(),
            0,
            error,
            Some(failure_source.clone()),
        )),
        scenario: identity(),
    });

    assert_eq!(
        outcome.terminal_source(),
        Some(&failure_source),
        "the failure's location is the one the fold will carry, so it is the one reported",
    );
    assert_eq!(
        outcome.steps().first().and_then(StepOutcome::source),
        Some(&record_source),
        "the control: the record's own, different copy is untouched",
    );
}

/// Every status reports its scenario identity (SRC-5, SRC-8).
#[test]
fn every_status_reports_the_scenario_identity() {
    for status in [
        ScenarioStatus::Passed,
        ScenarioStatus::Skipped,
        ScenarioStatus::Failed,
    ] {
        let outcome = ScenarioOutcome::new(ScenarioOutcomeParts {
            status,
            steps: Vec::new(),
            skip: None,
            failure: None,
            scenario: identity(),
        });
        assert_eq!(outcome.scenario_path(), PATH, "for status {status:?}");
        assert_eq!(outcome.scenario_line(), Some(41), "for status {status:?}");
    }
}

/// `scenario_path()` names the plan's document, never the step's (SRC-5).
///
/// Every other row in this file uses one document for both the identity and
/// the step location, so an accessor that returned the step's path would pass
/// them. This row gives the step a different document and asserts both sides:
/// the scenario identity keeps the plan's path, and the terminal and folded
/// step sources keep the step's own.
#[test]
fn the_scenario_path_is_not_the_step_path() {
    let source = SourceLocation::new_static(STEP_PATH, 7, Some(2));
    let error = crate::execution::ExecutionError::StepNotFound {
        index: 0,
        keyword: crate::StepKeyword::Given,
        text: "an undefined step".to_owned(),
        feature_path: STEP_PATH.to_owned(),
        scenario_name: "fold".to_owned(),
    };
    let outcome = ScenarioOutcome::new(ScenarioOutcomeParts {
        status: ScenarioStatus::Failed,
        steps: vec![failed_step(Some(&source))],
        skip: None,
        failure: Some(ScenarioFailure::step(identity(), 0, error, Some(source))),
        scenario: identity(),
    });

    assert_eq!(
        outcome.scenario_path(),
        PATH,
        "the outcome names the plan's document, not the step's",
    );
    assert_eq!(
        outcome.terminal_source().map(SourceLocation::path),
        Some(STEP_PATH),
        "the terminal source keeps the step's own document",
    );

    let Err(folded) = outcome.into_harness_result() else {
        panic!("a failing step must fold to a failure");
    };
    assert_eq!(
        folded.scenario_path(),
        PATH,
        "the folded failure names the plan's document, not the step's",
    );
    assert_eq!(
        folded.step_source().map(SourceLocation::path),
        Some(STEP_PATH),
        "the folded failure keeps the step's own document",
    );
}
