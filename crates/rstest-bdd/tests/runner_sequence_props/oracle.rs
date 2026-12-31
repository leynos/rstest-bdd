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
        case.arrangement,
        case.scenario_line,
        case.allow_skipped,
        case.fail_on_skipped,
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
pub(crate) fn predict(
    steps: &[PlannedStep],
    arrangement: Arrangement,
    scenario_line: Option<u32>,
    allow_skipped: bool,
    fail_on_skipped: bool,
) -> Expected {
    // The effective policy the rules state: a run permits a skip when the plan
    // permits it or policy does not fail on skips, and policy forces a failure
    // exactly when the skip is not permitted and fail_on_skipped is enabled.
    let effective_allow = allow_skipped || !fail_on_skipped;
    let forced = !effective_allow && fail_on_skipped;
    let mut expected = Expected {
        status: ScenarioStatus::Passed,
        steps: Vec::with_capacity(steps.len()),
        skip: None,
        failure: None,
        scenario_path: SOURCE.to_owned(),
        scenario_line,
        executed: Vec::new(),
        readings: Vec::new(),
        bypassed: Vec::new(),
        fold: ExpectedFold::Pass,
    };
    if steps.is_empty() {
        expected.status = ScenarioStatus::Failed;
        expected.failure = Some(empty_failure(scenario_line));
        expected.fold = ExpectedFold::Fail(empty_failure(scenario_line));
        return expected;
    }
    let mut visible = SENTINEL;
    let mut stopped = false;
    for (index, planned) in steps.iter().enumerate() {
        let source = planned.shape.location(index);
        if stopped {
            expected.bypassed.push(index);
            expected.steps.push(ExpectedStep {
                index,
                keyword: planned.keyword,
                text: planned.kind.text(index),
                source,
                status: StepStatus::Bypassed,
                skip_message: None,
                failure: None,
                value: None,
            });
            continue;
        }
        let (record, stop) = step_outcome(index, planned.kind, arrangement, &mut visible);
        if planned.kind.logs_its_position() {
            expected.executed.push(index);
        }
        if planned.kind == Kind::Observe && planned.keyword == StepKeyword::When {
            expected.readings.push(ExpectedReading {
                observer: index,
                value: if arrangement == Arrangement::NoProbe {
                    None
                } else {
                    Some(visible)
                },
            });
        }
        expected.steps.push(ExpectedStep {
            index,
            keyword: planned.keyword,
            text: planned.kind.text(index),
            source: source.clone(),
            status: record.status,
            skip_message: record.skip_message,
            failure: record.failure,
            value: record.value,
        });
        match stop {
            Some(Stop::Skip { message }) => {
                expected.status = ScenarioStatus::Skipped;
                expected.skip = Some(ExpectedSkip {
                    index,
                    message,
                    source: source.clone(),
                    allow_skipped: effective_allow,
                    forced_failure: forced,
                });
                if forced {
                    expected.fold = ExpectedFold::Fail(ExpectedFailure {
                        site: FailureSite::ForcedSkip(index),
                        kind: None,
                        step_source: source,
                        scenario_path: SOURCE.to_owned(),
                        scenario_line,
                    });
                }
                stopped = true;
            }
            Some(Stop::Fail { kind }) => {
                let failure = ExpectedFailure {
                    site: FailureSite::Step(index),
                    kind: Some(kind),
                    step_source: source,
                    scenario_path: SOURCE.to_owned(),
                    scenario_line,
                };
                expected.status = ScenarioStatus::Failed;
                expected.fold = ExpectedFold::Fail(failure.clone());
                expected.failure = Some(failure);
                stopped = true;
            }
            None => {}
        }
    }
    expected
}
