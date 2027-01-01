//! Pure fold kernels for scenario outcomes.
//!
//! `policy.rs` owns the decision logic of a run: what a step result means and
//! how details and a terminal become a `ScenarioOutcome`. The functions in
//! this module are the parts of that logic that can be stated over plain data,
//! so the Verus proof root `verus/scenario_fold/main.rs` can import them with
//! `#[path]` and prove the properties that hold for plans of unbounded length.
//!
//! Each kernel function has a single definition. Under the proof build its
//! status arguments are the proof tree's specification types; ordinary builds
//! use the runtime's [`StepStatus`] and [`FoldVerdict`]. Specifications and
//! proof blocks are attributes gated on `cfg(verus_keep_ghost)`, which the
//! ordinary toolchain erases. `scripts/check_verus_kernel_bridge.py` verifies
//! that the proof root imports this file and that every verified function
//! carries its contract attribute.

#[cfg(verus_keep_ghost)]
use vstd::prelude::{SpecAdd, SpecOrd, SpecSub, int, proof, verus, verus_spec};
#[cfg(verus_keep_ghost)]
use vstd::view::View;

#[cfg(not(verus_keep_ghost))]
use crate::runner::outcome::StepStatus;
#[cfg(verus_keep_ghost)]
use crate::spec::{FoldVerdict, StepStatus, TerminalKind};

/// The decision the harness fold makes about an outcome.
///
/// Ordered: an explicit failure wins, then an empty plan, then a forced skip,
/// and otherwise the outcome passes. The caller keeps the failure payload the
/// outcome already carries; the kernel decides only which case applies.
#[cfg(not(verus_keep_ghost))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FoldVerdict {
    /// The outcome carried an explicit failure.
    ExplicitFailure,
    /// The plan contained no invocations.
    EmptyPlan,
    /// A skip the policy does not permit failed the suite.
    ForcedSkip,
    /// The outcome is a success.
    Pass,
}

/// Whether a step status ends a run, and whether that terminal skips or
/// fails.
///
/// The shipped twin of the proof tree's `TerminalKind`. The drivers stop at the
/// first terminal, and `terminal_of` names that terminal from the recorded
/// status.
#[cfg(not(verus_keep_ghost))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TerminalKind {
    /// The run stopped on a skip.
    Skip,
    /// The run stopped on a fail.
    Fail,
}

/// Whether a step status ends a run, and whether that terminal skips or
/// fails.
///
/// A skip and a fail are terminal; a passed or bypassed record never ends a
/// run. The drivers stop at the first terminal and record every later
/// invocation as bypassed.
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::terminal_contract(status, result),
))]
#[must_use]
pub(crate) const fn terminal_of(status: StepStatus) -> Option<TerminalKind> {
    // Verus cannot select an arm through a trigger on an enum argument, so
    // each arm appeals to the lemma for its own status; the `match` below is
    // the decision itself.
    match status {
        StepStatus::Skipped => {
            #[cfg(verus_keep_ghost)]
            proof! { crate::spec::lemma_terminal_skipped(); }
            Some(TerminalKind::Skip)
        }
        StepStatus::Failed => {
            #[cfg(verus_keep_ghost)]
            proof! { crate::spec::lemma_terminal_failed(); }
            Some(TerminalKind::Fail)
        }
        StepStatus::Passed => {
            #[cfg(verus_keep_ghost)]
            proof! { crate::spec::lemma_terminal_passed(); }
            None
        }
        StepStatus::Bypassed => {
            #[cfg(verus_keep_ghost)]
            proof! { crate::spec::lemma_terminal_bypassed(); }
            None
        }
    }
}

/// Render the first terminal of an outcome's step records, if any.
///
/// The first terminal in plan order is the event that stopped the run: the
/// drivers break at it and record every later invocation as bypassed, so no
/// later record is a terminal itself. Reading the first terminal from the
/// records is therefore the same as capturing the event in the driver loop.
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::first_terminal_contract(
            statuses@,
            match result {
                Some(k) => Some(k as int),
                None => None,
            },
        ),
))]
#[must_use]
pub(crate) fn first_terminal_index(statuses: &[StepStatus]) -> Option<usize> {
    let mut index: usize = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            index <= statuses.len(),
            forall|j: int| 0 <= j < index as int ==> crate::spec::terminal_spec(
                statuses@[j],
            ).is_none(),
            crate::spec::no_terminal_before(statuses@, index as int),
        decreases statuses.len() - index,
    ))]
    while index < statuses.len() {
        #[expect(clippy::indexing_slicing, reason = "the loop guard bounds `index`")]
        let status = statuses[index];
        if terminal_of(status).is_some() {
            #[cfg(verus_keep_ghost)]
            proof! {
                crate::spec::lemma_no_terminal_before_le(
                    statuses@,
                    index as int,
                );
            }
            return Some(index);
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            crate::spec::lemma_no_terminal_before(statuses@, index as int + 1);
        }
        index += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { crate::spec::lemma_no_terminal_before(statuses@, statuses.len() as int); }
    None
}

/// Fold the two policy flags into the record's effective permission and
/// forced-failure flag.
///
/// The effective `allow_skipped` is `plan_allows_skipping || !fail_on_skipped`
/// and `forced_failure` is `!allow_skipped && fail_on_skipped`. The second
/// half is the record's own invariant: a skip whose effective permission is
/// true is never a forced failure.
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::policy_contract(plan_allows_skipping, fail_on_skipped, result),
))]
#[must_use]
pub(crate) const fn resolve_skip_policy(
    plan_allows_skipping: bool,
    fail_on_skipped: bool,
) -> (bool, bool) {
    let allow_skipped = plan_allows_skipping || !fail_on_skipped;
    let forced_failure = !allow_skipped && fail_on_skipped;
    (allow_skipped, forced_failure)
}

/// The pure harness fold: decide whether an outcome is a success, and if not,
/// which case makes it a failure.
///
/// The rule is ordered: an explicit failure wins, then an empty plan, then a
/// forced skip; otherwise the outcome is a pass.
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::fold_contract(explicit_failure, step_count, forced, result),
))]
#[must_use]
pub(crate) fn fold_harness_result(
    explicit_failure: bool,
    step_count: usize,
    forced: bool,
) -> FoldVerdict {
    if explicit_failure {
        return FoldVerdict::ExplicitFailure;
    }
    if step_count == 0 {
        return FoldVerdict::EmptyPlan;
    }
    if forced {
        return FoldVerdict::ForcedSkip;
    }
    FoldVerdict::Pass
}

#[cfg(test)]
mod tests {
    //! Unit tests for the fold kernels' pure decisions.
    //!
    //! These pin the terminal classification, the fold ordering and the
    //! first-terminal search that the policy and outcome code delegate to.

    use super::{
        FoldVerdict,
        TerminalKind,
        first_terminal_index,
        fold_harness_result,
        terminal_of,
    };
    use crate::runner::outcome::StepStatus;

    #[test]
    fn terminal_of_names_the_two_terminal_statuses() {
        assert!(
            terminal_of(StepStatus::Skipped) == Some(TerminalKind::Skip),
            "a skipped record ends the run as a skip"
        );
        assert!(
            terminal_of(StepStatus::Failed) == Some(TerminalKind::Fail),
            "a failed record ends the run as a failure"
        );
        assert!(
            terminal_of(StepStatus::Passed).is_none(),
            "a passed record continues the run"
        );
        assert!(
            terminal_of(StepStatus::Bypassed).is_none(),
            "a bypassed record is not a terminal"
        );
    }

    #[test]
    fn fold_harness_result_orders_failure_then_empty_then_forced_skip() {
        assert_eq!(
            fold_harness_result(true, 0, true),
            FoldVerdict::ExplicitFailure,
            "an explicit failure outranks the empty plan and the forced skip"
        );
        assert_eq!(
            fold_harness_result(false, 0, true),
            FoldVerdict::EmptyPlan,
            "an empty plan fails even when a skip is forced"
        );
        assert_eq!(
            fold_harness_result(false, 2, true),
            FoldVerdict::ForcedSkip,
            "a forced skip fails the suite"
        );
        assert_eq!(
            fold_harness_result(false, 2, false),
            FoldVerdict::Pass,
            "a permitted skip folds to a pass"
        );
    }

    #[test]
    fn first_terminal_index_finds_the_first_skip_or_fail() {
        let statuses = [
            StepStatus::Passed,
            StepStatus::Bypassed,
            StepStatus::Skipped,
            StepStatus::Failed,
        ];
        assert_eq!(
            first_terminal_index(&statuses),
            Some(2),
            "the skipped record at index 2 is the first terminal"
        );
        assert_eq!(
            first_terminal_index(&[StepStatus::Passed, StepStatus::Bypassed]),
            None,
            "a run with no terminal has no first terminal"
        );
    }
}
