//! Heap-free decision kernel for the runner-to-report conversion.
//!
//! `record_from` reads the plan's owned labels and step invocations and the
//! outcome's payloads, then reduces those facts to the `Copy` shapes defined
//! here and asks [`decide`] what to record. Keeping the decision in a kernel
//! with no `Vec`, `String` or `Arc` lets the bounded model checker explore
//! every status shape, failure site and policy combination symbolically:
//! CBMC cannot unwind a heap collection that the kernel never owns.

use crate::{reporting::conversion::ConversionError, runner::FailureKind};

/// The skip record's policy facts, as the decision reads them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SkipShape {
    /// Whether the outcome's effective policy permits the skip.
    pub(crate) effective_allows_skipped: bool,
    /// Whether the resolved policy forces the skip to fail the suite.
    pub(crate) forced_failure: bool,
}

impl SkipShape {
    /// Construct the shape from the two flags the decision reads.
    #[must_use]
    pub(crate) const fn new(effective_allows_skipped: bool, forced_failure: bool) -> Self {
        Self {
            effective_allows_skipped,
            forced_failure,
        }
    }
}

/// The terminal failure a failed outcome carries, reduced to what validation
/// reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FailureShape {
    /// A planned step failed.
    Step {
        /// Zero-based index of the failing invocation.
        index: usize,
        /// The failure classification, when the failure carried a step error.
        kind: Option<FailureKind>,
        /// The number of planned invocations.
        step_count: usize,
    },
    /// A step skip policy forced into a failure.
    ForcedSkip {
        /// The forced skip's policy facts, when the failure carried a skip
        /// record.
        skip: Option<SkipShape>,
    },
    /// A precondition skip policy forced into a failure.
    ForcedPreconditionSkip {
        /// The forced skip's policy facts, when the failure carried a skip
        /// record.
        skip: Option<SkipShape>,
    },
    /// The plan contained no invocations.
    EmptyPlan,
}

/// What a runner outcome reports, reduced to the facts `record_from` decides
/// on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OutcomeShape {
    /// The run passed.
    Passed {
        /// The number of planned invocations.
        step_count: usize,
        /// Whether the outcome also carried a skip or failure payload.
        has_extra_payload: bool,
    },
    /// The run skipped.
    Skipped {
        /// Whether the plan itself permits skipping.
        plan_allows_skipped: bool,
        /// The outcome's skip record, when it carried one.
        skip: Option<SkipShape>,
    },
    /// The run failed.
    Failed {
        /// Whether the plan itself permits skipping.
        plan_allows_skipped: bool,
        /// The outcome's failure record, when it carried one.
        failure: Option<FailureShape>,
    },
}

/// What the reporting status for one outcome must be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Decision {
    /// A passing record.
    Passed,
    /// A skipped record carrying the plan's permission and the policy's
    /// forced-failure consequence.
    Skipped {
        /// Whether the plan itself permits skipping.
        allow_skipped: bool,
        /// Whether policy forces the skip to fail the suite.
        forced_failure: bool,
    },
    /// A failed record carrying the failure kind.
    Failed {
        /// The failure classification the record reports.
        kind: FailureKind,
    },
}

/// Decide the reporting status for one outcome shape, or refuse the pair.
///
/// This is the whole decision `record_from` makes. It is total over the shape
/// set, preserves every failure as a failed record or a typed refusal, and
/// keeps the documented skip-policy rules in the one place Kani can explore
/// every boolean combination.
pub(crate) fn decide(shape: OutcomeShape) -> Result<Decision, ConversionError> {
    match shape {
        OutcomeShape::Passed {
            step_count,
            has_extra_payload,
        } => decide_passed(step_count, has_extra_payload),
        OutcomeShape::Skipped {
            plan_allows_skipped,
            skip,
        } => decide_skipped(plan_allows_skipped, skip),
        OutcomeShape::Failed {
            plan_allows_skipped,
            failure,
        } => decide_failed(plan_allows_skipped, failure),
    }
}

/// Decide a passing outcome, refusing an empty plan and contradictory payloads.
fn decide_passed(step_count: usize, has_extra_payload: bool) -> Result<Decision, ConversionError> {
    if step_count == 0 {
        return Err(ConversionError::EmptyPlan);
    }
    if has_extra_payload {
        return Err(ConversionError::InconsistentStatus {
            detail: "a passing outcome carries a skip or failure payload",
        });
    }
    Ok(Decision::Passed)
}

/// Decide a skipped outcome under the documented policy rules.
fn decide_skipped(
    plan_allows_skipped: bool,
    skip: Option<SkipShape>,
) -> Result<Decision, ConversionError> {
    let Some(skip) = skip else {
        return Err(ConversionError::InconsistentSkip {
            detail: "a skipped outcome carries no skip record",
        });
    };
    if skip.forced_failure && skip.effective_allows_skipped {
        return Err(ConversionError::PolicyMismatch {
            detail: "a skip cannot be both allowed and forced to fail",
        });
    }
    if skip.forced_failure && plan_allows_skipped {
        return Err(ConversionError::PolicyMismatch {
            detail: "a plan that permits skipping cannot produce a forced-failure skip",
        });
    }
    if plan_allows_skipped && !skip.effective_allows_skipped {
        return Err(ConversionError::PolicyMismatch {
            detail: "the outcome's effective policy does not include the plan's permission",
        });
    }
    Ok(Decision::Skipped {
        allow_skipped: plan_allows_skipped,
        forced_failure: skip.forced_failure,
    })
}

/// Decide a failed outcome, keeping the failure's kind and rejecting a
/// failure record that contradicts the plan or the skip policy.
fn decide_failed(
    plan_allows_skipped: bool,
    failure: Option<FailureShape>,
) -> Result<Decision, ConversionError> {
    let Some(failure) = failure else {
        return Err(ConversionError::InconsistentFailure {
            detail: "a failed outcome carries no failure record",
        });
    };
    match failure {
        FailureShape::Step {
            index,
            kind,
            step_count,
        } => decide_step_failure(index, kind, step_count),
        FailureShape::ForcedSkip { skip } | FailureShape::ForcedPreconditionSkip { skip } => {
            decide_forced_skip_failure(plan_allows_skipped, skip)
        }
        FailureShape::EmptyPlan => Ok(Decision::Failed {
            kind: FailureKind::EmptyPlan,
        }),
    }
}

/// Decide a step failure after checking its index names a planned invocation.
fn decide_step_failure(
    index: usize,
    kind: Option<FailureKind>,
    step_count: usize,
) -> Result<Decision, ConversionError> {
    if index >= step_count {
        return Err(ConversionError::StepMismatch {
            detail: "the failing step index is outside the plan",
        });
    }
    let Some(kind) = kind else {
        return Err(ConversionError::InconsistentFailure {
            detail: "a step failure carries no step error",
        });
    };
    Ok(Decision::Failed { kind })
}

/// Decide a forced-skip failure after checking it carries a forced, disallowed
/// skip under a plan that forbids skipping.
fn decide_forced_skip_failure(
    plan_allows_skipped: bool,
    skip: Option<SkipShape>,
) -> Result<Decision, ConversionError> {
    let Some(skip) = skip else {
        return Err(ConversionError::InconsistentFailure {
            detail: "a forced skip carries no skip record",
        });
    };
    if !skip.forced_failure || skip.effective_allows_skipped {
        return Err(ConversionError::PolicyMismatch {
            detail: "a forced-skip failure must carry a forced, disallowed skip",
        });
    }
    if plan_allows_skipped {
        return Err(ConversionError::PolicyMismatch {
            detail: "a plan that permits skipping cannot produce a forced-skip failure",
        });
    }
    Ok(Decision::Failed {
        kind: FailureKind::Other,
    })
}
