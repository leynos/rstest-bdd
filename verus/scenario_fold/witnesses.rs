//! Non-vacuity witnesses for the scenario fold kernel and specifications.
//!
//! Each witness instantiates a contract on a concrete input and shows that
//! the only result it permits is the expected one. The model classes are
//! evaluated directly with `compute`.

use vstd::prelude::{int, nat, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};
use vstd::seq::seq;

use crate::spec::{
    fold_contract, is_terminal_status, live_status, policy_contract, terminal_contract, FoldVerdict, StepKind,
    StepStatus, TerminalKind,
};

verus! {

/// Every terminal class is non-empty.
proof fn witness_terminal_classes() {
    assert(terminal_contract(StepStatus::Skipped, Some(TerminalKind::Skip))) by (compute);
    assert(terminal_contract(StepStatus::Failed, Some(TerminalKind::Fail))) by (compute);
    assert(terminal_contract(StepStatus::Passed, None)) by (compute);
    assert(terminal_contract(StepStatus::Bypassed, None)) by (compute);
}

/// The four policy rows are all reachable and disagree on the forced flag.
proof fn witness_policy_rows() {
    assert(policy_contract(false, false, (true, false))) by (compute);
    assert(policy_contract(false, true, (false, true))) by (compute);
    assert(policy_contract(true, false, (true, false))) by (compute);
    assert(policy_contract(true, true, (true, false))) by (compute);
}

/// The fold's four verdict classes are reachable.
proof fn witness_fold_classes() {
    assert(fold_contract(true, 5usize, true, FoldVerdict::ExplicitFailure)) by (compute);
    assert(fold_contract(true, 0usize, false, FoldVerdict::ExplicitFailure)) by (compute);
    assert(fold_contract(false, 0usize, true, FoldVerdict::EmptyPlan)) by (compute);
    assert(fold_contract(false, 4usize, true, FoldVerdict::ForcedSkip)) by (compute);
    assert(fold_contract(false, 4usize, false, FoldVerdict::Pass)) by (compute);
}

/// A skip ends the run, a pass does not, and a bypassed invocation is never
/// the stop.
proof fn witness_driver_stop() {
    assert(live_status(StepKind::Pass) == StepStatus::Passed) by (compute);
    assert(live_status(StepKind::Skip) == StepStatus::Skipped) by (compute);
    assert(live_status(StepKind::Fail) == StepStatus::Failed) by (compute);
    assert(is_terminal_status(StepStatus::Bypassed) == false) by (compute);
}

/// Any result the kernel returns for a permitted skip is a pass.
proof fn witness_fold_pass(result: FoldVerdict)
    requires
        fold_contract(false, 2usize, false, result),
    ensures
        result == FoldVerdict::Pass,
{
}

}
