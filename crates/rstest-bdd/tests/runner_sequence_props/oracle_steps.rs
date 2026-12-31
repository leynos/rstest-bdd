//! The per-kind interpreter: what one generated invocation's result is.
//!
//! Split from `oracle.rs` to keep every module inside the repository's
//! 400-line cap, along the seam between the declared meaning of one step kind
//! and the run-level fold the oracle applies around it. Both files are one
//! test-only module; nothing outside `oracle.rs` reads this file's items
//! directly.

use rstest_bdd::runner::{FailureKind, FailureSite, StepStatus, ValueFate};

use crate::{
    oracle::{ExpectedFailure, SKIP_MESSAGE, SOURCE},
    sequence::{Arrangement, Kind},
};

/// Why a step stopped the run.
pub(crate) enum Stop {
    /// The step asked for a skip.
    Skip {
        /// The step's reason.
        message: Option<String>,
    },
    /// The step failed.
    Fail {
        /// The failure's classification.
        kind: FailureKind,
    },
}

/// The record one invocation produces.
pub(crate) struct StepRecord {
    /// What happened.
    pub(crate) status: StepStatus,
    /// The skip reason, when it skipped.
    pub(crate) skip_message: Option<String>,
    /// The failure classification, when it failed.
    pub(crate) failure: Option<FailureKind>,
    /// What became of a returned value.
    pub(crate) value: Option<ValueFate>,
}

/// The fold's empty-plan failure.
pub(crate) fn empty_failure(scenario_line: Option<u32>) -> ExpectedFailure {
    ExpectedFailure {
        site: FailureSite::EmptyPlan,
        kind: None,
        step_source: None,
        scenario_path: SOURCE.to_owned(),
        scenario_line,
    }
}

/// Apply the declared meaning of one kind to the next step of the run.
pub(crate) fn step_outcome(
    index: usize,
    kind: Kind,
    arrangement: Arrangement,
    visible: &mut usize,
) -> (StepRecord, Option<Stop>) {
    let passed = |value: Option<ValueFate>| {
        (
            StepRecord {
                status: StepStatus::Passed,
                skip_message: None,
                failure: None,
                value,
            },
            None,
        )
    };
    match kind {
        Kind::Pass | Kind::Observe => passed(None),
        Kind::ReturnValue | Kind::ReturnUnmatchedValue => {
            let fate = if kind == Kind::ReturnValue {
                match arrangement {
                    Arrangement::NoProbe => ValueFate::NoMatch,
                    Arrangement::OneProbe => {
                        *visible = index;
                        ValueFate::Inserted
                    }
                    Arrangement::TwoProbes => ValueFate::AmbiguousIgnored,
                }
            } else {
                ValueFate::NoMatch
            };
            passed(Some(fate))
        }
        Kind::Skip => (
            StepRecord {
                status: StepStatus::Skipped,
                skip_message: Some(SKIP_MESSAGE.to_owned()),
                failure: None,
                value: None,
            },
            Some(Stop::Skip {
                message: Some(SKIP_MESSAGE.to_owned()),
            }),
        ),
        Kind::HandlerError | Kind::Panic | Kind::UnregisteredStep | Kind::MissingFixture => {
            let failure = kind.failure_kind().unwrap_or(FailureKind::Other);
            (
                StepRecord {
                    status: StepStatus::Failed,
                    skip_message: None,
                    failure: Some(failure),
                    value: None,
                },
                Some(Stop::Fail { kind: failure }),
            )
        }
    }
}
