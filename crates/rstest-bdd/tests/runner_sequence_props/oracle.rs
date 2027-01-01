//! A test-only reference interpreter for scenario plans.
//!
//! The production engine decides when a run stops, what it records, and how
//! the outcome folds. This module answers the same questions a second time,
//! from the plain description of a plan and the declared meaning of each step
//! kind, without calling `policy::assemble`, `SkipPolicy`, or any driver.
//!
//! # What the oracle reads
//!
//! The oracle takes the data that decides a run — the ordered kinds, the probe
//! arrangement the context is built with, whether the plan permits skipping,
//! whether policy fails on skips, and which shape of coordinate each invocation
//! carries — and derives the whole expected result from it: status, per-step
//! records, skip and failure records, the folded failure, the actions the
//! handlers must have logged, and the observer readings. A property compares
//! that derivation with what the production runner returned for the same
//! inputs, so a driver or assembler that drifted from the stated rules
//! disagrees with the oracle rather than with a restatement of its own code.

use rstest_bdd::{
    StepKeyword,
    runner::{FailureKind, FailureSite, ScenarioStatus, SourceLocation, StepStatus, ValueFate},
};

use crate::{
    oracle_steps::{Stop, empty_failure, step_outcome},
    sequence::{
        Arrangement,
        Kind,
        SENTINEL,
        located::{LocatedCase, Shape},
    },
};

/// The document every located plan names.
pub(crate) const SOURCE: &str = "notes/located-sequence.md";

/// The message the registered skipping step supplies.
pub(crate) const SKIP_MESSAGE: &str = "the sequence asked for a skip";

/// One invocation's expected record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExpectedStep {
    /// Zero-based position in the plan.
    pub(crate) index: usize,
    /// The keyword the invocation carries.
    pub(crate) keyword: StepKeyword,
    /// The text the plan supplies.
    pub(crate) text: String,
    /// The location the plan supplies for this invocation.
    pub(crate) source: Option<SourceLocation>,
    /// What happened to the invocation.
    pub(crate) status: StepStatus,
    /// The reason the step supplied, when it skipped.
    pub(crate) skip_message: Option<String>,
    /// The classification of its failure, when it failed.
    pub(crate) failure: Option<FailureKind>,
    /// What became of its returned value, when it returned one.
    pub(crate) value: Option<ValueFate>,
}

/// The terminal skip record the oracle predicts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExpectedSkip {
    /// The skipping step's index.
    pub(crate) index: usize,
    /// The reason the step supplied.
    pub(crate) message: Option<String>,
    /// Where the skipping step was written.
    pub(crate) source: Option<SourceLocation>,
    /// The effective permission the run resolved.
    pub(crate) allow_skipped: bool,
    /// Whether policy forces this skip to fail.
    pub(crate) forced_failure: bool,
}

/// The failure the oracle predicts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExpectedFailure {
    /// Where the failure sits.
    pub(crate) site: FailureSite,
    /// The classification of a step failure.
    pub(crate) kind: Option<FailureKind>,
    /// The failing step's location, or the skipping step's for a forced skip.
    pub(crate) step_source: Option<SourceLocation>,
    /// The scenario document.
    pub(crate) scenario_path: String,
    /// The scenario line, when the plan records one.
    pub(crate) scenario_line: Option<u32>,
}

/// What the fold produces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ExpectedFold {
    /// The outcome folds to a pass.
    Pass,
    /// The outcome folds to this failure.
    Fail(ExpectedFailure),
}

/// One observer's predicted reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ExpectedReading {
    /// The observer's index.
    pub(crate) observer: usize,
    /// What it reads from the probe name.
    pub(crate) value: Option<usize>,
}

/// Everything the oracle predicts for one generated case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Expected {
    /// The terminal status.
    pub(crate) status: ScenarioStatus,
    /// One record per planned invocation, in plan order.
    pub(crate) steps: Vec<ExpectedStep>,
    /// The terminal skip, when the run skipped.
    pub(crate) skip: Option<ExpectedSkip>,
    /// The outcome's failure channel, when the run failed.
    pub(crate) failure: Option<ExpectedFailure>,
    /// The scenario document every outcome carries.
    pub(crate) scenario_path: String,
    /// The scenario line, when one was supplied.
    pub(crate) scenario_line: Option<u32>,
    /// The indices whose handlers must have run, in execution order.
    pub(crate) executed: Vec<usize>,
    /// The readings every executed observer must have recorded.
    pub(crate) readings: Vec<ExpectedReading>,
    /// The indices that must never have run.
    pub(crate) bypassed: Vec<usize>,
    /// The folded result.
    pub(crate) fold: ExpectedFold,
}

/// One invocation's kind, keyword, and coordinate shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PlannedStep {
    /// Which registered step answers it.
    pub(crate) kind: Kind,
    /// The keyword it is invoked under.
    pub(crate) keyword: StepKeyword,
    /// The shape of coordinate the plan supplies for it.
    pub(crate) shape: Shape,
}

/// The plan-wide inputs one predicted run is derived from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RunFacts {
    /// The probe arrangement the context is built with.
    pub(crate) arrangement: Arrangement,
    /// The scenario line, when the plan records one.
    pub(crate) scenario_line: Option<u32>,
    /// Whether the plan itself permits a skip.
    pub(crate) allow_skipped: bool,
    /// Whether policy fails on a skip the plan does not permit.
    pub(crate) fail_on_skipped: bool,
}

impl RunFacts {
    /// The effective permission the rules state: a run permits a skip when the
    /// plan permits it or policy does not fail on skips.
    pub(crate) const fn effective_allow(self) -> bool {
        self.allow_skipped || !self.fail_on_skipped
    }

    /// Whether policy forces a skip to fold to a failure.
    pub(crate) const fn forced(self) -> bool { !self.effective_allow() && self.fail_on_skipped }
}

/// Derive the expected run of a located case.
///
/// The inputs are the data that decide the run — never the production
/// outcome — so the comparison is against the rules rather than against a
/// restatement of the implementation's fields.
pub(crate) fn predict_located(case: &LocatedCase) -> Expected {
    let steps: Vec<PlannedStep> = case
        .steps
        .iter()
        .map(|located| PlannedStep {
            kind: located.step.kind,
            keyword: located.step.keyword,
            shape: located.shape,
        })
        .collect();
    predict(
        &steps,
        RunFacts {
            arrangement: case.arrangement,
            scenario_line: case.scenario_line,
            allow_skipped: case.allow_skipped,
            fail_on_skipped: case.fail_on_skipped,
        },
    )
}

/// Derive the expected run of a plan of located steps.
///
/// # Why the whole run is folded here, not step by step
///
/// The oracle first computes the per-invocation facts the handlers determine
/// (what each kind means, what the probe fixture currently holds), then
/// applies the run-level rules — first terminal wins, everything after it is
/// bypassed, the policy decides whether a skip folds to a failure — in one
/// pass. Those rules are what the drivers and the assembler implement, and
/// they are stated here independently of them.
pub(crate) fn predict(steps: &[PlannedStep], facts: RunFacts) -> Expected {
    let mut expected = Expected {
        status: ScenarioStatus::Passed,
        steps: Vec::with_capacity(steps.len()),
        skip: None,
        failure: None,
        scenario_path: SOURCE.to_owned(),
        scenario_line: facts.scenario_line,
        executed: Vec::new(),
        readings: Vec::new(),
        bypassed: Vec::new(),
        fold: ExpectedFold::Pass,
    };
    if steps.is_empty() {
        return fold_empty_plan(expected, facts.scenario_line);
    }
    let mut visible = SENTINEL;
    let mut stopped = false;
    for (index, planned) in steps.iter().enumerate() {
        if stopped {
            expected.record_bypassed(index, *planned);
            continue;
        }
        let (record, stop) = (*planned).record(index, facts.arrangement, &mut visible);
        let reading = planned.reading(visible, facts.arrangement);
        expected.observe(index, *planned, reading);
        expected.steps.push(record);
        stopped = stop.is_some();
        if let Some(stop) = stop {
            expected.apply_stop(stop, index, facts);
        }
    }
    expected
}

/// The expected outcome of a plan with no steps: the runner records an
/// empty-plan failure rather than a pass.
fn fold_empty_plan(mut expected: Expected, scenario_line: Option<u32>) -> Expected {
    expected.status = ScenarioStatus::Failed;
    expected.failure = Some(empty_failure(scenario_line));
    expected.fold = ExpectedFold::Fail(empty_failure(scenario_line));
    expected
}

/// What an executed invocation contributes to the observer readings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Observation {
    /// The invocation records no reading.
    None,
    /// The invocation records a reading, `None` when no probe was arranged.
    Recorded(Option<usize>),
}

impl PlannedStep {
    /// The invocation's expected record and why it stopped the run, if it did.
    fn record(
        self,
        index: usize,
        arrangement: Arrangement,
        visible: &mut usize,
    ) -> (ExpectedStep, Option<Stop>) {
        let (outcome, stop) = step_outcome(index, self.kind, arrangement, visible);
        let expected = ExpectedStep {
            index,
            keyword: self.keyword,
            text: self.kind.text(index),
            source: self.shape.location(index),
            status: outcome.status,
            skip_message: outcome.skip_message,
            failure: outcome.failure,
            value: outcome.value,
        };
        (expected, stop)
    }

    /// What this invocation contributes to the observer readings.
    const fn reading(self, visible: usize, arrangement: Arrangement) -> Observation {
        if !matches!(
            (self.kind, self.keyword),
            (Kind::Observe, StepKeyword::When)
        ) {
            return Observation::None;
        }
        match arrangement {
            Arrangement::NoProbe => Observation::Recorded(None),
            _ => Observation::Recorded(Some(visible)),
        }
    }
}

impl Expected {
    /// Add the post-terminal bypass record for invocation `index`.
    fn record_bypassed(&mut self, index: usize, planned: PlannedStep) {
        self.bypassed.push(index);
        self.steps.push(ExpectedStep {
            index,
            keyword: planned.keyword,
            text: planned.kind.text(index),
            source: planned.shape.location(index),
            status: StepStatus::Bypassed,
            skip_message: None,
            failure: None,
            value: None,
        });
    }

    /// Fold one executed invocation's observation into `executed`/`readings`.
    fn observe(&mut self, index: usize, planned: PlannedStep, reading: Observation) {
        if planned.kind.logs_its_position() {
            self.executed.push(index);
        }
        let Observation::Recorded(value) = reading else {
            return;
        };
        self.readings.push(ExpectedReading {
            observer: index,
            value,
        });
    }

    /// The location the record at `index` carries.
    ///
    /// The engine records one step per planned invocation before any terminal
    /// runs, so the terminal's index always addresses the record just pushed.
    fn recorded_source(&self, index: usize) -> Option<SourceLocation> {
        self.steps.get(index).and_then(|step| step.source.clone())
    }

    /// Apply the run-level rules for the terminal at `index`.
    fn apply_stop(&mut self, stop: Stop, index: usize, facts: RunFacts) {
        match stop {
            Stop::Skip { message } => self.apply_skip(index, message, facts),
            Stop::Fail { kind } => self.apply_fail(index, kind, facts),
        }
    }

    /// A skip ends the run; under a forcing policy it also folds to a failure.
    fn apply_skip(&mut self, index: usize, message: Option<String>, facts: RunFacts) {
        let source = self.recorded_source(index);
        self.status = ScenarioStatus::Skipped;
        self.skip = Some(ExpectedSkip {
            index,
            message,
            source: source.clone(),
            allow_skipped: facts.effective_allow(),
            forced_failure: facts.forced(),
        });
        if facts.forced() {
            self.fold = ExpectedFold::Fail(ExpectedFailure {
                site: FailureSite::ForcedSkip(index),
                kind: None,
                step_source: source,
                scenario_path: SOURCE.to_owned(),
                scenario_line: facts.scenario_line,
            });
        }
    }

    /// A step failure ends the run and occupies both failure channels.
    fn apply_fail(&mut self, index: usize, kind: FailureKind, facts: RunFacts) {
        let failure = ExpectedFailure {
            site: FailureSite::Step(index),
            kind: Some(kind),
            step_source: self.recorded_source(index),
            scenario_path: SOURCE.to_owned(),
            scenario_line: facts.scenario_line,
        };
        self.status = ScenarioStatus::Failed;
        self.fold = ExpectedFold::Fail(failure.clone());
        self.failure = Some(failure);
    }
}
