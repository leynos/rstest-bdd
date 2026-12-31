//! Policy, fold-precedence, and terminal lemmas for the scenario outcome fold.
//!
//! These connect the policy contract and the harness fold contract to the
//! behaviour the outcome translation relies on:
//!
//! - INV-forced-skip: a skip fails the suite exactly when the effective
//!   permission is false; `resolve_skip_policy` never marks a forced failure
//!   as allowed.
//! - Fold precedence: `fold_harness_result` reports an explicit failure ahead
//!   of an empty plan ahead of a forced skip, and treats a permitted skip as
//!   a pass.
//! - Terminal identity: a failed status is the `Fail` terminal and a passed
//!   status is not a terminal at all.

use vstd::prelude::{verus, SpecEq};
use vstd::seq::seq;

use crate::spec::{
    first_terminal_contract, fold_contract, no_terminal_before, policy_contract, terminal_contract,
    FoldVerdict, StepStatus, TerminalKind,
};

verus! {

/// The harness fold's verdict is a product of the policy and the failure:
/// with no explicit failure the fold fails on an empty plan or a forced skip,
/// and passes otherwise.
pub proof fn lemma_fold_verdict(
    step_count: usize,
    allow_skipped: bool,
    fail_on_skipped: bool,
)
    ensures
        fold_contract(
            false,
            step_count,
            !allow_skipped && fail_on_skipped,
            if step_count == 0 {
                FoldVerdict::EmptyPlan
            } else if !allow_skipped && fail_on_skipped {
                FoldVerdict::ForcedSkip
            } else {
                FoldVerdict::Pass
            },
        ),
{
}

/// A skip fails the suite exactly when the resolved policy does not permit
/// it, and the kernel never calls a permitted skip forced.
pub proof fn lemma_forced_skip_rule(plan_allows_skipping: bool, fail_on_skipped: bool)
    ensures
        policy_contract(
            plan_allows_skipping,
            fail_on_skipped,
            (
                plan_allows_skipping || !fail_on_skipped,
                !(plan_allows_skipping || !fail_on_skipped) && fail_on_skipped,
            ),
        ),
{
}

/// A first-terminal contract's `Some` outcome is satisfiable.
pub proof fn lemma_witness_first_terminal_skipped()
    ensures
        first_terminal_contract(
            seq![StepStatus::Passed, StepStatus::Skipped, StepStatus::Bypassed],
            Some(1),
        ),
{
    assert(no_terminal_before(
        seq![StepStatus::Passed, StepStatus::Skipped, StepStatus::Bypassed],
        1,
    )) by (compute);
}

/// A failed status is a terminal kind `Fail`.
pub proof fn lemma_terminal_contract_failed_status(result: Option<TerminalKind>)
    requires
        terminal_contract(StepStatus::Failed, result),
    ensures
        result == Some(TerminalKind::Fail),
{
}

/// A passed status is not a terminal.
pub proof fn lemma_terminal_contract_passed(result: Option<TerminalKind>)
    requires
        terminal_contract(StepStatus::Passed, result),
    ensures
        result.is_none(),
{
}

}
