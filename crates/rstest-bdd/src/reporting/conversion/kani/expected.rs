//! Independent decision table for the conversion kernel's Kani harness.
//!
//! The table reads the raw symbolic input fields and spells out every valid
//! decision and typed refusal independently of the production `OutcomeShape`
//! and `decide` implementation, so the harness compares the production kernel
//! against a separately written specification rather than against itself.

use super::{KernelInput, KernelSite};
use crate::{
    reporting::conversion::{ConversionError, decision::Decision},
    runner::FailureKind,
};

/// The independently written decision table for one kernel input.
///
/// This reads the raw symbolic fields rather than the production `OutcomeShape`
/// and spells out every valid decision and every typed refusal, so a wrong
/// failure kind, a dropped policy flag, or a changed error detail fails the
/// harness even though the production kernel still returns some result.
pub(super) fn expected_decision(input: &KernelInput) -> Result<Decision, Refusal> {
    match &input.site {
        KernelSite::Passed {
            step_count,
            extra_payload,
        } => expected_passed(*step_count, *extra_payload),
        KernelSite::Skipped { has_skip } => expected_skipped(
            input.plan_allows,
            input.effective_allows,
            input.forced,
            *has_skip,
        ),
        KernelSite::UnrecordedFailure => Err(Refusal::FailedWithoutRecord),
        KernelSite::StepFailure { index, step_count } => {
            expected_step_failure(*index, input.kind, *step_count)
        }
        KernelSite::ForcedSkip { has_skip } | KernelSite::ForcedPreconditionSkip { has_skip } => {
            expected_forced_skip_failure(
                input.plan_allows,
                input.effective_allows,
                input.forced,
                *has_skip,
            )
        }
        KernelSite::EmptyPlan => Ok(Decision::Failed {
            kind: FailureKind::EmptyPlan,
        }),
    }
}

/// The documented decision for a passing shape.
fn expected_passed(step_count: usize, has_extra_payload: bool) -> Result<Decision, Refusal> {
    if step_count == 0 {
        return Err(Refusal::EmptyPlan);
    }
    if has_extra_payload {
        return Err(Refusal::PassingPayload);
    }
    Ok(Decision::Passed)
}

/// The documented decision for a skipped shape.
fn expected_skipped(
    plan_allows_skipped: bool,
    effective_allows_skipped: bool,
    forced_failure: bool,
    has_skip: bool,
) -> Result<Decision, Refusal> {
    if !has_skip {
        return Err(Refusal::SkippedWithoutRecord);
    }
    if forced_failure && effective_allows_skipped {
        return Err(Refusal::PermittedForcedSkip);
    }
    if forced_failure && plan_allows_skipped {
        return Err(Refusal::ForcedSkipUnderPermissivePlan);
    }
    if plan_allows_skipped && !effective_allows_skipped {
        return Err(Refusal::OutcomeDeniesPlanPermission);
    }
    Ok(Decision::Skipped {
        allow_skipped: plan_allows_skipped,
        forced_failure,
    })
}

/// The documented decision for a step-failure shape.
fn expected_step_failure(
    index: usize,
    kind: Option<FailureKind>,
    step_count: usize,
) -> Result<Decision, Refusal> {
    if index >= step_count {
        return Err(Refusal::FailureIndexOutsidePlan);
    }
    let Some(kind) = kind else {
        return Err(Refusal::StepFailureWithoutError);
    };
    Ok(Decision::Failed { kind })
}

/// The documented decision for a forced-skip failure shape.
fn expected_forced_skip_failure(
    plan_allows_skipped: bool,
    effective_allows_skipped: bool,
    forced_failure: bool,
    has_skip: bool,
) -> Result<Decision, Refusal> {
    if !has_skip {
        return Err(Refusal::ForcedSkipWithoutRecord);
    }
    if !forced_failure || effective_allows_skipped {
        return Err(Refusal::ForcedSkipNotForced);
    }
    if plan_allows_skipped {
        return Err(Refusal::ForcedSkipFailureUnderPermissivePlan);
    }
    Ok(Decision::Failed {
        kind: FailureKind::Other,
    })
}

/// Whether `actual` equals the concrete `literal`.
///
/// The comparison is an explicit byte loop bounded by the literal's own
/// constant length, rather than `&str` equality: `actual` comes from a
/// symbolic branch, so CBMC would otherwise lower the comparison to `memcmp`
/// over a symbolic length and never finish unwinding.
fn eq_literal(actual: &str, literal: &'static str) -> bool {
    let expected = literal.as_bytes();
    if actual.len() != expected.len() {
        return false;
    }
    let bytes = actual.as_bytes();
    let mut index = 0;
    while index < expected.len() {
        let (Some(actual_byte), Some(expected_byte)) = (bytes.get(index), expected.get(index))
        else {
            return false;
        };
        if actual_byte != expected_byte {
            return false;
        }
        index += 1;
    }
    true
}

/// The refusal code for a production conversion error.
///
/// Every refusal compares its field or detail with a concrete literal, so every
/// `memcmp` CBMC lowers is bounded by that literal's length; an error whose
/// detail is not a documented rejection maps to [`Refusal::Undocumented`].
pub(super) fn refusal_of(error: &ConversionError) -> Refusal {
    match error {
        ConversionError::EmptyPlan => Refusal::EmptyPlan,
        ConversionError::InconsistentStatus { detail } => {
            status_refusal(detail).unwrap_or(Refusal::Undocumented)
        }
        ConversionError::InconsistentSkip { detail } => {
            skip_refusal(detail).unwrap_or(Refusal::Undocumented)
        }
        ConversionError::InconsistentFailure { detail } => {
            failure_refusal(detail).unwrap_or(Refusal::Undocumented)
        }
        ConversionError::StepMismatch { detail } => {
            step_refusal(detail).unwrap_or(Refusal::Undocumented)
        }
        ConversionError::PolicyMismatch { detail } => {
            policy_refusal(detail).unwrap_or(Refusal::Undocumented)
        }
        ConversionError::IdentityMismatch { .. } => Refusal::Undocumented,
    }
}

/// The refusal code for an inconsistent-status detail, if documented.
fn status_refusal(detail: &str) -> Option<Refusal> {
    if eq_literal(
        detail,
        "a passing outcome carries a skip or failure payload",
    ) {
        Some(Refusal::PassingPayload)
    } else {
        None
    }
}

/// The refusal code for an inconsistent-skip detail, if documented.
fn skip_refusal(detail: &str) -> Option<Refusal> {
    if eq_literal(detail, "a skipped outcome carries no skip record") {
        Some(Refusal::SkippedWithoutRecord)
    } else {
        None
    }
}

/// The refusal code for an inconsistent-failure detail, if documented.
fn failure_refusal(detail: &str) -> Option<Refusal> {
    if eq_literal(detail, "a failed outcome carries no failure record") {
        Some(Refusal::FailedWithoutRecord)
    } else if eq_literal(detail, "a step failure carries no step error") {
        Some(Refusal::StepFailureWithoutError)
    } else if eq_literal(detail, "a forced skip carries no skip record") {
        Some(Refusal::ForcedSkipWithoutRecord)
    } else {
        None
    }
}

/// The refusal code for a step-mismatch detail, if documented.
fn step_refusal(detail: &str) -> Option<Refusal> {
    if eq_literal(detail, "the failing step index is outside the plan") {
        Some(Refusal::FailureIndexOutsidePlan)
    } else {
        None
    }
}

/// The refusal code for a policy-mismatch detail, if documented.
fn policy_refusal(detail: &str) -> Option<Refusal> {
    if eq_literal(detail, "a skip cannot be both allowed and forced to fail") {
        Some(Refusal::PermittedForcedSkip)
    } else if eq_literal(
        detail,
        "a plan that permits skipping cannot produce a forced-failure skip",
    ) {
        Some(Refusal::ForcedSkipUnderPermissivePlan)
    } else if eq_literal(
        detail,
        "the outcome's effective policy does not include the plan's permission",
    ) {
        Some(Refusal::OutcomeDeniesPlanPermission)
    } else if eq_literal(
        detail,
        "a forced-skip failure must carry a forced, disallowed skip",
    ) {
        Some(Refusal::ForcedSkipNotForced)
    } else if eq_literal(
        detail,
        "a plan that permits skipping cannot produce a forced-skip failure",
    ) {
        Some(Refusal::ForcedSkipFailureUnderPermissivePlan)
    } else {
        None
    }
}

/// The independently written code for one typed conversion refusal.
///
/// The harness works on this `Copy` code rather than on the production
/// `ConversionError`, whose detail strings carry symbolic lengths CBMC would
/// compare through unbounded `memcmp` loops. The kernel's own refusal is
/// mapped to the same code, so a refusal with an undocumented variant or a
/// different detail maps to `0` and fails the comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Refusal {
    /// An undocumented variant or detail.
    Undocumented,
    /// A zero-step passing outcome.
    EmptyPlan,
    /// A passing outcome carrying a skip or failure payload.
    PassingPayload,
    /// A skipped outcome carrying no skip record.
    SkippedWithoutRecord,
    /// A skip both permitted and forced to fail.
    PermittedForcedSkip,
    /// A forced-failure skip under a plan that permits skipping.
    ForcedSkipUnderPermissivePlan,
    /// An outcome denying the plan's skip permission.
    OutcomeDeniesPlanPermission,
    /// A failed outcome carrying no failure record.
    FailedWithoutRecord,
    /// A step failure whose index is outside the plan.
    FailureIndexOutsidePlan,
    /// A step failure carrying no step error.
    StepFailureWithoutError,
    /// A forced skip carrying no skip record.
    ForcedSkipWithoutRecord,
    /// A forced-skip failure whose skip is permitted or not forced.
    ForcedSkipNotForced,
    /// A forced-skip failure under a plan that permits skipping.
    ForcedSkipFailureUnderPermissivePlan,
}

/// Whether the kernel's result is the documented refusal.
///
/// The refusal is mapped to a `Copy` code so the comparison is a fieldless
/// enum match, not a symbolic string comparison.
pub(super) fn refusal_matches(
    result: &Result<Decision, ConversionError>,
    expected: Refusal,
) -> bool {
    result
        .as_ref()
        .err()
        .map_or(Refusal::Undocumented, refusal_of)
        == expected
}
