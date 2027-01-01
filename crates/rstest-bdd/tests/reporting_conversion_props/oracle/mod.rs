//! The independent decision-table oracle.
//!
//! Everything here is derived from a [`PlanSpec`], a [`PolicySpec`] and the
//! documented rules of the reporting layer, with no call into
//! `reporting::conversion`, `reporting::junit` or `reporting::json`: the
//! oracle encodes those rules directly and independently. A property compares
//! the production record and its rendered reports against these values, so a
//! rule that moves in production without moving the specification fails the
//! property.
//!
//! # Two statuses, deliberately kept apart
//!
//! A runner outcome has the status the runner produced; the *fold*
//! (`into_harness_result`) applies skip policy and the empty-plan rule on top;
//! and the *report record* is the conversion's projection, which carries a
//! forced skip as a `Skipped(forced_failure = true)` record rather than as a
//! failure. Those three are not one status, and this oracle models each
//! separately so a property cannot confuse them:
//!
//! - the runner status and folded failure site come from the plan, the terminal event and the
//!   policy booleans;
//! - the record status is `Passed`, `Skipped` (with its permission and forced-failure flags) or
//!   `Failed` (with a kind and a terminal);
//! - the `JUnit` counts follow the documented `(tests, skipped, failures)` table, where a forced
//!   skip counts as all three.

mod json;
mod junit;

use rstest_bdd::{
    reporting::{FailedScenario, ScenarioRecord, ScenarioStatus, SkippedScenario},
    runner::{
        FailureKind,
        FailureSite,
        ScenarioOutcome,
        ScenarioStatus as RunnerStatus,
        StepStatus,
    },
};

use super::spec::{PlanSpec, PolicySpec, StepKind, StepShape};

/// The expected record content of one case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Oracle {
    /// The scenario name the plan supplied.
    pub(super) name: String,
    /// The non-Gherkin document path.
    pub(super) source: &'static str,
    /// The scenario's declared line, when known.
    pub(super) scenario_line: Option<u32>,
    /// The scenario tags.
    pub(super) tags: Vec<String>,
    /// Whether the plan itself permits skipping.
    pub(super) allow_skipped: bool,
    /// The coordinate shape every invocation carries.
    pub(super) shape: StepShape,
    /// The record status the conversion must produce.
    pub(super) status: RecordStatus,
    /// The terminal coordinates the record must carry, when a terminal
    /// invocation exists and the shape supplies a location.
    pub(super) terminal: Option<(String, u32, Option<u32>)>,
    /// The skip message the terminal event supplied, when the case skips.
    pub(super) skip_message: Option<String>,
}

/// The reporting status the converted record must carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RecordStatus {
    /// The run passed.
    Passed,
    /// The run skipped; `forced` says whether policy turns it into a failure.
    Skipped {
        /// Whether skip policy forces the suite to fail.
        forced: bool,
    },
    /// The run failed for the given cause.
    Failed(FailedCause),
}

/// Why the record reports a failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FailedCause {
    /// The step at the given index failed with the given classification.
    Step(usize, FailureKind),
    /// The plan had no steps, whatever terminal event it also carried.
    EmptyPlan,
}

impl Oracle {
    /// Derive the expected record content from the spec and policy.
    pub(crate) fn of(spec: &PlanSpec, policy: PolicySpec) -> Self {
        let base = Self {
            name: spec.name.clone(),
            source: spec.source,
            scenario_line: spec.scenario_line,
            tags: spec.tags.clone(),
            allow_skipped: spec.allow_skipped,
            shape: spec.shape,
            status: RecordStatus::Passed,
            terminal: None,
            skip_message: None,
        };
        // The empty-plan rule takes precedence over every terminal event: a
        // plan with no steps is malformed whether or not its precondition also
        // rejected it, so the outcome, the fold and the record all agree on
        // the `EmptyPlan` failure.
        if spec.steps.is_empty() {
            return base.with_status(RecordStatus::Failed(FailedCause::EmptyPlan), None);
        }
        if let Some(rejection) = spec.precondition.rejected() {
            let forced = !spec.allow_skipped && policy.fail_on_skipped;
            return base.with_skip(rejection.clone(), None, forced);
        }
        match spec.terminal_event() {
            None => base,
            Some((index, StepKind::Skip)) => {
                let forced = !spec.allow_skipped && policy.fail_on_skipped;
                base.with_skip(
                    Some(super::steps::SKIP_MESSAGE.to_owned()),
                    Some(index),
                    forced,
                )
            }
            Some((index, kind)) => {
                let Some(failure_kind) = kind.failure_kind() else {
                    panic!("a non-skip terminal must classify as a failure: {kind:?}");
                };
                base.with_status(
                    RecordStatus::Failed(FailedCause::Step(index, failure_kind)),
                    Some(index),
                )
            }
        }
    }

    /// Attach a failure status and its terminal invocation's index, if any.
    fn with_status(mut self, status: RecordStatus, terminal_index: Option<usize>) -> Self {
        self.status = status;
        self.terminal = terminal_index.and_then(|index| self.location(index));
        self
    }

    /// Attach a skip status, its message, and its policy consequence.
    fn with_skip(
        mut self,
        message: Option<String>,
        terminal_index: Option<usize>,
        forced: bool,
    ) -> Self {
        self.skip_message = message;
        self.status = RecordStatus::Skipped { forced };
        self.terminal = terminal_index.and_then(|index| self.location(index));
        self
    }

    /// The coordinates the plan supplies for the invocation at `index`.
    fn location(&self, index: usize) -> Option<(String, u32, Option<u32>)> {
        let line = 100 + 10 * u32::try_from(index).unwrap_or(0);
        let column = 3 + u32::try_from(index).unwrap_or(0);
        match self.shape {
            StepShape::LineAndColumn => Some((self.source.to_owned(), line, Some(column))),
            StepShape::LineOnly => Some((self.source.to_owned(), line, None)),
            StepShape::Absent => None,
        }
    }

    /// The failure kind the record must report, when it is a failed record.
    pub(super) fn failure_kind(&self) -> Option<FailureKind> {
        match self.status {
            RecordStatus::Passed | RecordStatus::Skipped { .. } => None,
            RecordStatus::Failed(FailedCause::Step(_, kind)) => Some(kind),
            RecordStatus::Failed(FailedCause::EmptyPlan) => Some(FailureKind::EmptyPlan),
        }
    }

    /// The documented `JUnit` contribution `(tests, skipped, failures)`.
    pub(crate) fn counts(&self) -> (usize, usize, usize) {
        match self.status {
            RecordStatus::Passed => (1, 0, 0),
            RecordStatus::Skipped { forced: false } => (1, 1, 0),
            RecordStatus::Skipped { forced: true } => (1, 1, 1),
            RecordStatus::Failed(_) => (1, 0, 1),
        }
    }

    /// Assert the runner outcome, before conversion, matches the oracle.
    pub(crate) fn assert_fold(&self, spec: &PlanSpec, outcome: &ScenarioOutcome) {
        assert_eq!(
            outcome.status(),
            self.runner_status(spec),
            "runner status must match the oracle for {spec:?}",
        );
        assert_step_statuses(spec, outcome);
        let folded = outcome.clone().into_harness_result();
        assert_eq!(
            folded.err().map(|failure| failure.site()),
            self.folded_site(spec),
            "the folded failure site must match the oracle for {spec:?}",
        );
        let expected_skip = match self.status {
            RecordStatus::Skipped { forced } => Some(forced),
            _ => None,
        };
        assert_eq!(
            outcome
                .skip()
                .map(rstest_bdd::runner::ScenarioSkip::forced_failure),
            expected_skip,
            "the outcome's forced-failure flag must match the oracle for {spec:?}",
        );
    }

    /// The runner status the outcome must carry.
    fn runner_status(&self, spec: &PlanSpec) -> RunnerStatus {
        if !spec.steps.is_empty() && spec.precondition.is_some() {
            return RunnerStatus::Skipped;
        }
        match self.status {
            RecordStatus::Passed => RunnerStatus::Passed,
            RecordStatus::Skipped { .. } => RunnerStatus::Skipped,
            RecordStatus::Failed(_) => RunnerStatus::Failed,
        }
    }

    /// The failure site `into_harness_result` must report, if any.
    ///
    /// The fold checks the empty plan before skip policy, so an empty plan
    /// folds to `EmptyPlan` even when its precondition skip is permitted, and
    /// assembly now produces that same failure directly.
    fn folded_site(&self, spec: &PlanSpec) -> Option<FailureSite> {
        if spec.steps.is_empty() {
            return Some(FailureSite::EmptyPlan);
        }
        match self.status {
            RecordStatus::Passed | RecordStatus::Skipped { forced: false } => None,
            RecordStatus::Skipped { forced: true } => {
                if spec.precondition.is_some() {
                    Some(FailureSite::ForcedPreconditionSkip)
                } else {
                    spec.terminal_event()
                        .map(|(index, _)| FailureSite::ForcedSkip(index))
                }
            }
            RecordStatus::Failed(FailedCause::Step(index, _)) => Some(FailureSite::Step(index)),
            RecordStatus::Failed(FailedCause::EmptyPlan) => Some(FailureSite::EmptyPlan),
        }
    }

    /// Assert the converted record's identity fields against the oracle.
    pub(crate) fn assert_record(&self, record: &ScenarioRecord) {
        assert_eq!(record.scenario_name(), self.name.as_str());
        assert_eq!(record.feature_path(), self.source);
        assert_eq!(
            record.line(),
            self.scenario_line,
            "the record line must equal the plan's, absent included",
        );
        assert_eq!(
            record.tags(),
            self.tags.as_slice(),
            "the record tags must be the plan's",
        );
        match (&self.status, record.status()) {
            (RecordStatus::Passed, ScenarioStatus::Passed) => {}
            (RecordStatus::Skipped { forced }, ScenarioStatus::Skipped(details)) => {
                self.assert_skipped_details(details, *forced);
            }
            (RecordStatus::Failed(cause), ScenarioStatus::Failed(details)) => {
                self.assert_failed_details(details, *cause);
            }
            (expected, actual) => {
                panic!("record status must be {expected:?}, got {actual:?}");
            }
        }
    }

    /// Assert a skipped record's payload against the oracle.
    fn assert_skipped_details(&self, details: &SkippedScenario, forced: bool) {
        assert_eq!(details.message(), self.skip_message.as_deref());
        assert_eq!(
            details.allow_skipped(),
            self.allow_skipped,
            "the record must carry the plan's own permission, not the ambient policy",
        );
        assert_eq!(
            details.forced_failure(),
            forced,
            "the forced-failure consequence must match the policy",
        );
        self.assert_terminal(
            details.terminal_path(),
            details.terminal_line(),
            details.terminal_column(),
        );
    }

    /// Assert a failed record's payload against the oracle.
    fn assert_failed_details(&self, details: &FailedScenario, cause: FailedCause) {
        let Some(kind) = self.failure_kind() else {
            panic!("missing kind for {cause:?}");
        };
        assert_eq!(
            details.kind(),
            kind,
            "failure kind must match the oracle for {cause:?}",
        );
        assert_eq!(
            details.scenario_path(),
            Some(self.source),
            "a failure must carry the scenario's document",
        );
        assert_eq!(details.scenario_line(), self.scenario_line);
        self.assert_terminal(
            details.terminal_path(),
            details.terminal_line(),
            details.terminal_column(),
        );
    }

    /// Assert the terminal coordinates against the oracle's terminal.
    fn assert_terminal(&self, path: Option<&str>, line: Option<u32>, column: Option<u32>) {
        let expected = self.terminal.as_ref();
        assert_eq!(path, expected.map(|(path, ..)| path.as_str()));
        assert_eq!(line, expected.map(|(_, line, _)| *line));
        assert_eq!(column, expected.and_then(|(_, _, column)| *column));
    }

    /// The lowercase wire label for a failure kind, derived independently of
    /// `reporting::status::failure_kind_label`.
    pub(super) fn wire_label(kind: FailureKind) -> &'static str {
        match kind {
            FailureKind::Undefined => "undefined",
            FailureKind::MissingFixture => "missing_fixture",
            FailureKind::Assertion => "assertion",
            FailureKind::Panic => "panic",
            FailureKind::Other => "other",
            FailureKind::EmptyPlan => "empty_plan",
            other => panic!("the oracle has no label for failure kind {other:?}"),
        }
    }
}

/// The status the oracle expects for the step at `index`.
fn expected_step_status(spec: &PlanSpec, index: usize) -> StepStatus {
    if spec.precondition.is_some() {
        return StepStatus::Bypassed;
    }
    match spec.terminal_event() {
        Some((at, StepKind::Skip)) if index == at => StepStatus::Skipped,
        Some((at, _)) if index == at => StepStatus::Failed,
        Some((at, _)) if index > at => StepStatus::Bypassed,
        _ => StepStatus::Passed,
    }
}

/// Assert every per-step record's status.
fn assert_step_statuses(spec: &PlanSpec, outcome: &ScenarioOutcome) {
    for (index, step) in outcome.steps().iter().enumerate() {
        let expected = expected_step_status(spec, index);
        assert_eq!(
            step.status(),
            expected,
            "step {index} status must match the oracle for {spec:?}",
        );
    }
}
