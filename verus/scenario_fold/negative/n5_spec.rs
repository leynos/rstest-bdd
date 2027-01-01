//! Specifications and driver model for the scenario outcome fold.
//!
//! `StepStatus`, `TerminalKind` and `FoldVerdict` are the proof tree's
//! models of the production status and fold operations. The `*_contract`
//! functions are the postconditions the production kernel must meet, stated
//! over a driver model: a run over a plan whose invocations declare a pass, a
//! skip, or a failure (`StepKind`). `driver_statuses` records what a driver
//! produces for a plan: the first terminal runs and ends the run, every later
//! invocation is bypassed, and everything before it passed.
//!
//! The model is not part of the trusted base: `model_lemmas.rs` proves the
//! properties that connect the kernel to this abstract driver model (not to
//! the production drivers): the statuses `driver_statuses` records for a plan
//! have the first-terminal shape, `first_terminal_index` recovers that model's
//! stop, and the harness fold's verdict follows the policy.

use vstd::prelude::{int, nat, verus, SpecEq, SpecOrd, SpecSub};
use vstd::seq::Seq;

verus! {

/// The proof tree's model of one step record's status.
///
/// The variants mirror the production `StepStatus`. The bridge check does not
/// compare the two because the kernel gives this type to the verified
/// signatures and the production type to the shipped ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepStatus {
    /// The step ran and succeeded.
    Passed,
    /// The step ran and requested a skip.
    Skipped,
    /// The step ran and failed.
    Failed,
    /// The step followed the terminal event and was not executed.
    Bypassed,
}

/// Whether a terminal skips or fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalKind {
    /// The run stopped on a skip.
    Skip,
    /// The run stopped on a failure.
    Fail,
}

/// The decision the harness fold makes about an outcome.
///
/// Ordered: an explicit failure wins, then an empty plan, then a forced skip,
/// and otherwise the outcome passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoldVerdict {
    /// The outcome carried an explicit failure.
    ExplicitFailure,
    /// The plan contained no invocations.
    EmptyPlan,
    /// A skip the policy does not permit failed the suite.
    ForcedSkip,
    /// The outcome is a success.
    Pass,
}

/// The specification twin of `terminal_of`.
pub open spec fn terminal_spec(status: StepStatus) -> Option<TerminalKind> {
    match status {
        StepStatus::Skipped => Some(TerminalKind::Skip),
        StepStatus::Failed => Some(TerminalKind::Fail),
        StepStatus::Passed => None,
        StepStatus::Bypassed => None,
    }
}

/// The postcondition of `terminal_of`: only a skip or a fail status ends a
/// run, and the kind names which one.
pub open spec fn terminal_contract(status: StepStatus, result: Option<TerminalKind>) -> bool {
    match status {
        StepStatus::Skipped => result == Some(TerminalKind::Skip),
        StepStatus::Failed => result == Some(TerminalKind::Fail),
        StepStatus::Passed => result == None,
        StepStatus::Bypassed => result == None,
    }
}

/// The postcondition of `first_terminal_index`: `Some(k)` exactly when the
/// statuses before `k` are not terminals and the status at `k` is, and `None`
/// when no status is a terminal.
pub open spec fn first_terminal_contract(
    statuses: Seq<StepStatus>,
    result: Option<int>,
) -> bool {
    match result {
        Some(k) => (0 <= k && k < statuses.len()) && terminal_spec(statuses[k]).is_some()
            && no_terminal_before(statuses, k),
        None => no_terminal_before(statuses, statuses.len() as int),
    }
}

/// No recorded status at an index below `n` is a terminal, defined by
/// induction so a proof can open one index at a time.
pub open spec fn no_terminal_before(statuses: Seq<StepStatus>, n: int) -> bool
    decreases n,
{
    if n <= 0 {
        true
    } else {
        no_terminal_before(statuses, n - 1)
            && (n - 1 < statuses.len() ==> terminal_spec(statuses[n - 1]).is_none())
    }
}

/// `no_terminal_before` is monotone downward: a longer prefix with no
/// terminal implies a shorter one with no terminal.
pub proof fn lemma_no_terminal_before_le(statuses: Seq<StepStatus>, n: int)
    requires
        0 <= n,
    ensures
        no_terminal_before(statuses, n) ==> no_terminal_before(statuses, n - 1),
    decreases n,
{
    if n > 0 {
        lemma_no_terminal_before_le(statuses, n - 1);
    }
}

/// The closed form of [`no_terminal_before`].
pub proof fn lemma_no_terminal_before(statuses: Seq<StepStatus>, n: int)
    requires
        0 <= n,
    ensures
        no_terminal_before(statuses, n) == (forall|j: int|
            0 <= j < n && j < statuses.len() ==> terminal_spec(statuses[j]).is_none()),
    decreases n,
{
    if n > 0 {
        lemma_no_terminal_before(statuses, n - 1);
    }
}

/// The postcondition of `resolve_skip_policy`: the effective permission is
/// `plan_allows_skipping || !fail_on_skipped`, the forced flag is
/// `!allow_skipped && fail_on_skipped`, and a forced failure is never allowed.
pub open spec fn policy_contract(
    plan_allows_skipping: bool,
    fail_on_skipped: bool,
    result: (bool, bool),
) -> bool {
    let (allow_skipped, forced_failure) = result;
    allow_skipped == (plan_allows_skipping || !fail_on_skipped)
        && forced_failure == (!allow_skipped && fail_on_skipped)
        && !(forced_failure && allow_skipped)
}

/// The postcondition of `fold_harness_result`: an explicit failure wins, an
/// empty plan fails next, a forced skip fails next, and otherwise the outcome
/// passes.
pub open spec fn fold_contract(
    explicit_failure: bool,
    step_count: usize,
    forced: bool,
    result: FoldVerdict,
) -> bool {
    if explicit_failure {
        result == FoldVerdict::ExplicitFailure
    } else if step_count == 0 {
        result == FoldVerdict::EmptyPlan
    } else if forced {
        result == FoldVerdict::ForcedSkip
    } else {
        result == FoldVerdict::Pass
    }
}

/// What one planned invocation declares.
pub enum StepKind {
    /// The invocation passes and the run continues.
    Pass,
    /// The invocation requests a skip.
    Skip,
    /// The invocation fails.
    Fail,
}

/// The status of an invocation before any stop is considered.
pub open spec fn live_status(kind: StepKind) -> StepStatus {
    match kind {
        StepKind::Pass => StepStatus::Passed,
        StepKind::Skip => StepStatus::Skipped,
        StepKind::Fail => StepStatus::Failed,
    }
}

/// Whether a status ends a run.
pub open spec fn is_terminal_status(st: StepStatus) -> bool {
    terminal_spec(st).is_some()
}

/// The first stop in the prefix `0..upto` of a plan, if any: the smallest
/// index whose invocation is a skip or a failure.
pub open spec fn first_terminal_of_prefix(plan: Seq<StepKind>, upto: int) -> Option<int>
    decreases upto,
{
    if upto <= 0 {
        None
    } else {
        match first_terminal_of_prefix(plan, upto - 1) {
            Some(t) => Some(t),
            None => if is_terminal_status(live_status(plan[upto - 1])) {
                Some(upto - 1)
            } else {
                None
            },
        }
    }
}

/// The first stop in a whole plan.
pub open spec fn first_terminal_of_plan(plan: Seq<StepKind>) -> Option<int> {
    first_terminal_of_prefix(plan, plan.len() as int)
}

/// The statuses a driver records for the first `upto` invocations of a plan
/// when it breaks at the first terminal: every earlier invocation passes, the
/// terminal is a skip or a fail, and every later invocation is bypassed.
///
/// Defined by induction on `upto` so the proof reasons one recorded
/// invocation at a time: the record through `upto - 1` is the record through
/// `upto - 2` with one status appended.
pub open spec fn expected_prefix(plan: Seq<StepKind>, upto: int) -> Seq<StepStatus>
    decreases upto,
{
    if upto <= 0 {
        Seq::empty()
    } else {
        expected_prefix(plan, upto - 1).push(
            if first_terminal_of_prefix(plan, upto - 1).is_some() {
                StepStatus::Bypassed
            } else if upto == 1 && is_pass_kind(plan[upto - 1]) {
                StepStatus::Bypassed
            } else {
                live_status(plan[upto - 1])
            },
        )
    }
}

/// Whether a kind is a pass.
pub open spec fn is_pass_kind(kind: StepKind) -> bool {
    matches!(kind, StepKind::Pass)
}

/// Seeded fault N5: the statuses the faulty model records for a plan.
pub open spec fn driver_statuses(plan: Seq<StepKind>) -> Seq<StepStatus> {
    expected_prefix(plan, plan.len() as int)
}

}

verus! {

/// The contract for the `Skipped` arm of `terminal_of`.
pub open spec fn terminal_contract_skipped() -> bool {
    terminal_contract(StepStatus::Skipped, Some(TerminalKind::Skip))
}

/// The contract for the `Failed` arm of `terminal_of`.
pub open spec fn terminal_contract_failed() -> bool {
    terminal_contract(StepStatus::Failed, Some(TerminalKind::Fail))
}

/// The contract for the `Passed` arm of `terminal_of`.
pub open spec fn terminal_contract_passed() -> bool {
    terminal_contract(StepStatus::Passed, None)
}

/// The contract for the `Bypassed` arm of `terminal_of`.
pub open spec fn terminal_contract_bypassed() -> bool {
    terminal_contract(StepStatus::Bypassed, None)
}

/// The lemma for the `Skipped` arm of `terminal_of`.
pub proof fn lemma_terminal_skipped()
    ensures
        terminal_contract_skipped(),
{
}

/// The lemma for the `Failed` arm of `terminal_of`.
pub proof fn lemma_terminal_failed()
    ensures
        terminal_contract_failed(),
{
}

/// The lemma for the `Passed` arm of `terminal_of`.
pub proof fn lemma_terminal_passed()
    ensures
        terminal_contract_passed(),
{
}

/// The lemma for the `Bypassed` arm of `terminal_of`.
pub proof fn lemma_terminal_bypassed()
    ensures
        terminal_contract_bypassed(),
{
}

}
