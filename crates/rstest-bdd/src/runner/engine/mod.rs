//! The scenario engine, split into policy, the shared step handling, and two
//! drivers.
//!
//! [`policy`] holds every decision a run makes and does no I/O: it classifies
//! a step's result and assembles the terminal outcome. [`drive`] holds what
//! both drivers would otherwise decide twice — the request view and the
//! step-result record. `drive_sync` and `drive_async` are then each a `for`
//! loop, an executor call, and a `break`, differing only in whether the call is
//! awaited.
//!
//! A driver contains no `if` on a step result, because the stop decision
//! reaches it as a [`policy::Terminal`] it hands straight back to `assemble`.
//!
//! The split is not cosmetic, and it is not the only one available. One shared
//! loop is expressible — write it against a boxed next-poll future and give
//! each driver a poller — and D23 records why it was rejected: the synchronous
//! entry point is a plain `fn`, so sharing the loop would make it depend on a
//! poller that never yields, with nothing in the type system to enforce it.
//! Sharing the *decisions* gets the same protection against drift without that
//! assumption, because a decision that is not written twice cannot disagree
//! with itself.
//!
//! The whole of the decision logic is checkable with hand-built values, which
//! is why `policy` has no `StepContext`, no registry, and no `async` in any
//! signature.
//!
//! This module is private to `runner`, and `classify`, `assemble`,
//! `StepDecision`, `Terminal`, `SkipPolicy`, and `Absorbed` are `pub(crate)`:
//! they are this milestone's internal decomposition of one public entry point,
//! not adopted API. Publishing them would freeze a shape that exists to be
//! refactored behind `run_scenario`.

pub(super) mod drive;
pub(super) mod drive_async;
pub(super) mod drive_sync;
pub(crate) mod policy;
pub(crate) use policy::{SkipPolicy, Terminal, absorb, assemble, step_outcome};

#[cfg(test)]
mod policy_tests;

/// Record a scenario rejected by its precondition, before any step runs.
///
/// This is the engine entry point behind
/// [`precondition_skip`](crate::runner::precondition_skip): the caller has
/// already evaluated the predicate, so the engine only resolves and applies
/// the skip policy and records every planned invocation as bypassed.
pub(crate) fn precondition_skip<H>(
    plan: &crate::runner::ScenarioPlan,
    scope: &mut crate::runner::scope::ScenarioScope<'_, '_, H>,
    rejection: Option<String>,
) -> crate::runner::ScenarioOutcome {
    let (fail_on_skipped, _ctx) = scope.split();
    precondition_skip_outcome(plan, fail_on_skipped, rejection)
}

/// Record a rejected precondition from an explicit `fail_on_skipped` value.
///
/// The caller has already resolved the run-start policy, so this path reads
/// no process-global state and needs no [`ScenarioScope`]: the generated
/// precondition bridge uses it with the value resolved once at run start, the
/// same way [`MacroStepBridge`](crate::context::step_bridge::MacroStepBridge)
/// is handed its policy.
pub(crate) fn precondition_skip_outcome(
    plan: &crate::runner::ScenarioPlan,
    fail_on_skipped: bool,
    rejection: Option<String>,
) -> crate::runner::ScenarioOutcome {
    let policy = policy::SkipPolicy::resolve(plan.allow_skipped(), fail_on_skipped);
    drive::precondition_skip(plan, policy, rejection)
}
