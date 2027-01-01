//! Read a production run back into the oracle's vocabulary and compare.
//!
//! Split from `oracle.rs` so each file stays inside the repository's 400-line
//! cap along the seam the two obligations provide: `oracle.rs` owns the
//! reference interpreter, and this file owns the projection of a real
//! [`Run`](super::sequence::Run) and the field-by-field comparison.

use rstest_bdd::runner::{FailureKind, ScenarioFailure, ScenarioOutcome, ScenarioSkip};

use crate::{
    oracle::{
        Expected,
        ExpectedFailure,
        ExpectedFold,
        ExpectedReading,
        ExpectedSkip,
        ExpectedStep,
    },
    sequence::{Reading, Run},
};

/// One invocation as a run recorded it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ActualStep {
    /// Zero-based position in the plan.
    pub(crate) index: usize,
    /// The keyword the plan recorded.
    pub(crate) keyword: rstest_bdd::StepKeyword,
    /// The step text the plan recorded.
    pub(crate) text: String,
    /// The location the plan supplied.
    pub(crate) source: Option<rstest_bdd::runner::SourceLocation>,
    /// What happened.
    pub(crate) status: rstest_bdd::runner::StepStatus,
    /// The reason the step supplied, when it skipped.
    pub(crate) skip_message: Option<String>,
    /// The classification of its failure, when it failed.
    pub(crate) failure: Option<FailureKind>,
    /// What became of its returned value.
    pub(crate) value: Option<rstest_bdd::runner::ValueFate>,
}

/// The skip record as a run recorded it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ActualSkip {
    /// The skipping step's index.
    pub(crate) index: usize,
    /// The reason the step supplied.
    pub(crate) message: Option<String>,
    /// Where the skipping step was written.
    pub(crate) source: Option<rstest_bdd::runner::SourceLocation>,
    /// The effective permission the run resolved.
    pub(crate) allow_skipped: bool,
    /// Whether policy forces this skip to fail.
    pub(crate) forced_failure: bool,
}

/// The failure record as a run recorded it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ActualFailure {
    /// Where the failure sits.
    pub(crate) site: rstest_bdd::runner::FailureSite,
    /// The classification of a step failure.
    pub(crate) kind: Option<FailureKind>,
    /// The failing or skipping step's location.
    pub(crate) step_source: Option<rstest_bdd::runner::SourceLocation>,
    /// The scenario document.
    pub(crate) scenario_path: String,
    /// The scenario line.
    pub(crate) scenario_line: Option<u32>,
}

/// What the fold of a real run produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ActualFold {
    /// The run folded to a pass.
    Pass,
    /// The run folded to this failure.
    Fail(ActualFailure),
}

/// A whole real run, in the oracle's vocabulary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Actual {
    /// The terminal status.
    pub(crate) status: rstest_bdd::runner::ScenarioStatus,
    /// One record per planned invocation.
    pub(crate) steps: Vec<ActualStep>,
    /// The terminal skip, when the run skipped.
    pub(crate) skip: Option<ActualSkip>,
    /// The outcome's failure channel.
    pub(crate) failure: Option<ActualFailure>,
    /// The scenario document.
    pub(crate) scenario_path: String,
    /// The scenario line.
    pub(crate) scenario_line: Option<u32>,
    /// The handlers that ran, in order.
    pub(crate) executed: Vec<usize>,
    /// What the observers read.
    pub(crate) readings: Vec<ExpectedReading>,
    /// The records the run marked bypassed.
    pub(crate) bypassed: Vec<usize>,
    /// The folded result.
    pub(crate) fold: ActualFold,
}

/// Read one production run into the oracle's vocabulary.
pub(crate) fn actual(run: &Run) -> Actual {
    let outcome = &run.outcome;
    Actual {
        status: outcome.status(),
        steps: outcome
            .steps()
            .iter()
            .map(|record| ActualStep {
                index: record.index(),
                keyword: record.keyword(),
                text: record.text().to_owned(),
                source: record.source().cloned(),
                status: record.status(),
                skip_message: record.skip_message().map(str::to_owned),
                failure: record.failure_kind(),
                value: record.value_insertion(),
            })
            .collect(),
        skip: outcome.skip().map(actual_skip),
        failure: outcome.failure().map(actual_failure),
        scenario_path: outcome.scenario_path().to_owned(),
        scenario_line: outcome.scenario_line(),
        executed: run.executed.clone(),
        readings: run
            .readings
            .iter()
            .map(|reading: &Reading| ExpectedReading {
                observer: reading.observer,
                value: reading.value,
            })
            .collect(),
        bypassed: outcome
            .steps()
            .iter()
            .filter(|record| record.status() == rstest_bdd::runner::StepStatus::Bypassed)
            .map(rstest_bdd::runner::StepOutcome::index)
            .collect(),
        fold: match outcome.clone().into_harness_result() {
            Ok(()) => ActualFold::Pass,
            Err(failure) => ActualFold::Fail(actual_failure(&failure)),
        },
    }
}

/// Read a skip record.
fn actual_skip(skip: &ScenarioSkip) -> ActualSkip {
    ActualSkip {
        index: skip.at(),
        message: skip.message().map(str::to_owned),
        source: skip.source().cloned(),
        allow_skipped: skip.allow_skipped(),
        forced_failure: skip.forced_failure(),
    }
}

/// Read a failure record.
fn actual_failure(failure: &ScenarioFailure) -> ActualFailure {
    ActualFailure {
        site: failure.site(),
        kind: failure.error().map(FailureKind::of),
        step_source: failure.step_source().cloned(),
        scenario_path: failure.scenario_path().to_owned(),
        scenario_line: failure.scenario_line(),
    }
}

/// Compare a prediction with a real run, field by field.
///
/// Returns every disagreement in one report, because a single mismatched
/// status tends to drag several later fields with it and a reader wants to
/// see all of them rather than fixing the first and re-running.
pub(crate) fn compare(expected: &Expected, actual: &Actual) -> Result<(), String> {
    let mut mismatches = Vec::new();
    compare_status(&mut mismatches, expected, actual);
    compare_steps(&mut mismatches, expected, actual);
    compare_skip(&mut mismatches, expected, actual);
    compare_failure(&mut mismatches, expected, actual);
    compare_identity(&mut mismatches, expected, actual);
    compare_trace(&mut mismatches, expected, actual);
    compare_fold(&mut mismatches, expected, actual);
    if mismatches.is_empty() {
        Ok(())
    } else {
        Err(mismatches.join("; "))
    }
}

/// Push a status disagreement, if any.
fn compare_status(mismatches: &mut Vec<String>, expected: &Expected, actual: &Actual) {
    if expected.status != actual.status {
        mismatches.push(format!(
            "status: expected {:?}, got {:?}",
            expected.status, actual.status
        ));
    }
}

/// Push a step-list disagreement, if any.
fn compare_steps(mismatches: &mut Vec<String>, expected: &Expected, actual: &Actual) {
    if !zip_eq(&expected.steps, &actual.steps) {
        mismatches.push(format!(
            "steps: expected {:?}, got {:?}",
            expected.steps, actual.steps
        ));
    }
}

/// Push a skip-record disagreement, if any.
fn compare_skip(mismatches: &mut Vec<String>, expected: &Expected, actual: &Actual) {
    if !optional_skip_eq(expected.skip.as_ref(), actual.skip.as_ref()) {
        mismatches.push(format!(
            "skip: expected {:?}, got {:?}",
            expected.skip, actual.skip
        ));
    }
}

/// Push a failure-record disagreement, if any.
fn compare_failure(mismatches: &mut Vec<String>, expected: &Expected, actual: &Actual) {
    if !optional_failure_eq(expected.failure.as_ref(), actual.failure.as_ref()) {
        mismatches.push(format!(
            "failure: expected {:?}, got {:?}",
            expected.failure, actual.failure
        ));
    }
}

/// Push scenario identity disagreements, if any.
fn compare_identity(mismatches: &mut Vec<String>, expected: &Expected, actual: &Actual) {
    compare_scalar(
        mismatches,
        "scenario path",
        &expected.scenario_path,
        &actual.scenario_path,
    );
    compare_scalar(
        mismatches,
        "scenario line",
        &expected.scenario_line,
        &actual.scenario_line,
    );
}

/// Push execution-trace disagreements, if any.
fn compare_trace(mismatches: &mut Vec<String>, expected: &Expected, actual: &Actual) {
    compare_scalar(
        mismatches,
        "executed log",
        &expected.executed,
        &actual.executed,
    );
    compare_scalar(
        mismatches,
        "observer readings",
        &expected.readings,
        &actual.readings,
    );
    compare_scalar(
        mismatches,
        "bypassed set",
        &expected.bypassed,
        &actual.bypassed,
    );
}

/// Push a folded-result disagreement, if any.
fn compare_fold(mismatches: &mut Vec<String>, expected: &Expected, actual: &Actual) {
    if !fold_agrees(expected, actual) {
        mismatches.push(format!(
            "fold: expected {:?}, got {:?}",
            expected.fold, actual.fold
        ));
    }
}

/// Whether two folds name the same failure, or both pass.
fn fold_agrees(expected: &Expected, actual: &Actual) -> bool {
    match (&expected.fold, &actual.fold) {
        (ExpectedFold::Pass, ActualFold::Pass) => true,
        (ExpectedFold::Fail(predicted), ActualFold::Fail(recorded)) => {
            expected_failure_eq(predicted, recorded)
        }
        _ => false,
    }
}

/// Whether two step lists agree element by element.
fn zip_eq(predicted: &[ExpectedStep], recorded: &[ActualStep]) -> bool {
    predicted.len() == recorded.len()
        && predicted
            .iter()
            .zip(recorded)
            .all(|(predicted, recorded)| recorded == predicted)
}

/// Whether two optional records are both absent or both agree.
fn optional_agrees<T, U>(
    predicted: Option<&T>,
    recorded: Option<&U>,
    agrees: fn(&T, &U) -> bool,
) -> bool {
    match (predicted, recorded) {
        (None, None) => true,
        (Some(predicted), Some(recorded)) => agrees(predicted, recorded),
        _ => false,
    }
}

/// Whether two optional skip records agree on every field.
fn optional_skip_eq(predicted: Option<&ExpectedSkip>, recorded: Option<&ActualSkip>) -> bool {
    optional_agrees(predicted, recorded, |p, r| r == p)
}

/// Compare two optional failure records for agreement on every field.
fn optional_failure_eq(
    predicted: Option<&ExpectedFailure>,
    recorded: Option<&ActualFailure>,
) -> bool {
    optional_agrees(predicted, recorded, expected_failure_eq)
}

/// Compare a predicted failure record with a recorded one, field by field.
fn expected_failure_eq(predicted: &ExpectedFailure, recorded: &ActualFailure) -> bool {
    predicted.site == recorded.site
        && predicted.kind == recorded.kind
        && predicted.step_source == recorded.step_source
        && predicted.scenario_path == recorded.scenario_path
        && predicted.scenario_line == recorded.scenario_line
}

/// Compare one field that implements `Debug + PartialEq`.
fn compare_scalar<T: std::fmt::Debug + PartialEq>(
    mismatches: &mut Vec<String>,
    field: &str,
    predicted: &T,
    recorded: &T,
) {
    if predicted != recorded {
        mismatches.push(format!("{field}: expected {predicted:?}, got {recorded:?}"));
    }
}

/// A predicted skip and a recorded skip are equal when every field agrees.
impl PartialEq<ExpectedSkip> for ActualSkip {
    fn eq(&self, other: &ExpectedSkip) -> bool {
        self.index == other.index
            && self.message == other.message
            && self.source == other.source
            && self.allow_skipped == other.allow_skipped
            && self.forced_failure == other.forced_failure
    }
}

/// A predicted step and a recorded step are equal when every field agrees.
impl PartialEq<ExpectedStep> for ActualStep {
    fn eq(&self, other: &ExpectedStep) -> bool {
        self.index == other.index
            && self.keyword == other.keyword
            && self.text == other.text
            && self.source == other.source
            && self.status == other.status
            && self.skip_message == other.skip_message
            && self.failure == other.failure
            && self.value == other.value
    }
}

/// A predicted failure and a recorded failure agree when every field does.
impl PartialEq<ExpectedFailure> for ActualFailure {
    fn eq(&self, other: &ExpectedFailure) -> bool { expected_failure_eq(other, self) }
}

/// Render an outcome compactly for a property failure message.
pub(crate) fn describe_outcome(outcome: &ScenarioOutcome) -> String {
    format!(
        "status={:?} steps={} skip={} failure={}",
        outcome.status(),
        outcome.steps().len(),
        outcome.skip().is_some(),
        outcome.failure().is_some(),
    )
}
