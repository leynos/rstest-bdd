//! INV-multipoll: an `Async`-mode step that yields many times runs every poll,
//! and the scenario's cleanup counts match the run's single cleanup.
//!
//! The asynchronous counterpart of [`modes`](modes.rs): there the step is polled
//! through the synchronous runner, here through `run_scenario_async` under a
//! current-thread Tokio runtime. The step suspends `YIELDS` times, and the
//! outcome is only `Passed` if every suspension was resumed. The fixture drop
//! counter covers fixture lifetime; a second plan returns a step-returned
//! override and checks that the scope's cleanup guard drops it while the
//! context is still alive, which is the assertion a removed cleanup would
//! fail.
//!
//! # Why the runtime is explicit and not `#[tokio::test]`
//!
//! The async runner is the driver under test, and an `Async`-mode step needs a
//! reactor to resume on. A current-thread runtime built here and driven by
//! `block_on` keeps the scenario on this thread, so the thread-local counters
//! are private to the test and no `#[serial]` is needed.

use std::cell::Cell;

use rstest_bdd::{
    StepContext,
    StepKeyword,
    runner::{
        ScenarioPlan,
        ScenarioPlanBuilder,
        ScenarioScope,
        ScenarioStatus,
        run_scenario,
        run_scenario_async,
    },
};
use rstest_bdd_macros::{given, then};

/// How many times the suspending step yields before it finishes.
const YIELDS: u32 = 4;

thread_local! {
    /// How many times the suspending step has been resumed on this thread.
    ///
    /// Thread-local so the two legs of the suite cannot observe each other's
    /// count: the value read belongs to the run this test drove.
    static RESUMES: Cell<u32> = const { Cell::new(0) };

    /// How many times the cleanup probe has been dropped on this thread.
    static DROPS: Cell<u32> = const { Cell::new(0) };

    /// How many times a step-returned override has been dropped on this thread.
    static OVERRIDE_DROPS: Cell<u32> = const { Cell::new(0) };
}

/// A fixture whose drop increments the per-thread drop counter.
#[derive(Debug)]
struct CleanupProbe;

impl Drop for CleanupProbe {
    fn drop(&mut self) { DROPS.with(|count| count.set(count.get() + 1)); }
}

/// A fixture factory the holding step declares.
#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[rstest::fixture]
fn cleanup_probe() -> CleanupProbe { CleanupProbe }

/// A value a step returns after yielding, and a fixture of the same type.
#[derive(Debug)]
struct OverrideProbe;

impl Drop for OverrideProbe {
    fn drop(&mut self) { OVERRIDE_DROPS.with(|count| count.set(count.get() + 1)); }
}

/// A quiet fixture of the override type, never dropped (statics do not drop).
static OVERRIDE_FIXTURE: OverrideProbe = OverrideProbe;

/// An `Async`-mode step that suspends `times` times before returning.
#[given("a multipoll async step yields {times:u32} times")]
async fn a_multipoll_async_step_yields(times: u32) {
    for _ in 0..times {
        tokio::task::yield_now().await;
        RESUMES.with(|count| count.set(count.get() + 1));
    }
}

/// An `Async`-mode step that suspends and then returns a step-returned
/// override of the `OverrideProbe` fixture type.
#[given("a multipoll async step yields {times:u32} times and returns an override")]
async fn a_multipoll_async_step_returns_an_override(times: u32) -> OverrideProbe {
    for _ in 0..times {
        tokio::task::yield_now().await;
        RESUMES.with(|count| count.set(count.get() + 1));
    }
    OverrideProbe
}

/// A holding step that borrows the cleanup probe fixture.
#[then("the cleanup probe is held")]
fn the_cleanup_probe_is_held(#[from(cleanup_probe)] _probe: &CleanupProbe) {}

/// The plan for one run: the yielding step then the holding step.
fn plan() -> ScenarioPlan {
    ScenarioPlanBuilder::new("multipoll", "notes/multipoll.md")
        .at_line(1)
        .step_at(
            StepKeyword::Given,
            format!("a multipoll async step yields {YIELDS} times"),
            3,
        )
        .step_at(StepKeyword::Then, "the cleanup probe is held", 4)
        .build()
}

/// The plan for the override case: the yielding step returns an override.
fn override_plan() -> ScenarioPlan {
    ScenarioPlanBuilder::new("multipoll override", "notes/multipoll.md")
        .at_line(1)
        .step_at(
            StepKeyword::Given,
            format!("a multipoll async step yields {YIELDS} times and returns an override"),
            3,
        )
        .build()
}

/// Run the plan through `run_scenario_async` on a fresh current-thread runtime.
fn run_planned(use_async: bool) -> rstest_bdd::runner::ScenarioOutcome {
    RESUMES.with(|count| count.set(0));
    DROPS.with(|count| count.set(0));
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        panic!("a current-thread runtime must be constructible");
    };
    runtime.block_on(async {
        let plan = plan();
        let probe_cell = StepContext::owned_cell(CleanupProbe);
        let mut ctx = StepContext::default();
        ctx.insert_owned::<CleanupProbe>("cleanup_probe", &probe_cell);
        let scope = ScenarioScope::new(&mut ctx).with_skip_policy(false);
        if use_async {
            run_scenario_async(&plan, scope).await
        } else {
            run_scenario(&plan, scope)
        }
    })
}

/// Every suspension of the step is resumed, and cleanup drops the probe once.
#[test]
fn a_multi_poll_async_step_runs_every_poll_and_cleans_up_once() {
    let outcome = run_planned(true);
    assert_eq!(
        outcome.status(),
        ScenarioStatus::Passed,
        "every suspension must be resumed: {outcome}",
    );
    assert_eq!(
        RESUMES.with(Cell::get),
        YIELDS,
        "the step must have been resumed exactly as many times as it yielded",
    );
    assert_eq!(
        DROPS.with(Cell::get),
        1,
        "the cleanup probe must be dropped exactly once when the run ends",
    );
}

/// The single-poll synchronous runner fails a suspending step and still cleans
/// the scope exactly once.
///
/// This is the negative control for the multi-poll claim: if the step did not
/// truly suspend, the synchronous run would pass too, and the async leg's
/// resumption count would prove nothing.
#[test]
fn a_single_poll_run_fails_a_suspending_step_and_cleans_up_once() {
    let outcome = run_planned(false);
    assert_eq!(
        outcome.status(),
        ScenarioStatus::Failed,
        "a single poll inside the runtime must fail the suspending step: {outcome}",
    );
    assert_eq!(
        RESUMES.with(Cell::get),
        0,
        "the step must not have been resumed",
    );
    assert_eq!(
        DROPS.with(Cell::get),
        1,
        "a failed run must still drop the cleanup probe exactly once",
    );
}

/// A multi-poll step's returned override is dropped by scope cleanup while the
/// context is still alive.
///
/// The drop count is read before `ctx` drops, so the assertion fails if the
/// cleanup guard is removed: without cleanup the override stays in the
/// context's map and its destructor runs only when `ctx` drops below. That is
/// the negative control for this test, and
/// [`a_context_dropped_without_scope_cleanup_defers_the_override_drop`]
/// demonstrates the same observation directly.
#[test]
fn a_multi_poll_override_is_dropped_by_scope_cleanup_while_ctx_is_alive() {
    OVERRIDE_DROPS.with(|count| count.set(0));
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        panic!("a current-thread runtime must be constructible");
    };
    let (outcome, drops_while_ctx_alive, drops_after_ctx_drop) = runtime.block_on(async {
        let plan = override_plan();
        let mut ctx = StepContext::default();
        ctx.insert("override_probe", &OVERRIDE_FIXTURE);
        let outcome = {
            let scope = ScenarioScope::new(&mut ctx).with_skip_policy(false);
            run_scenario_async(&plan, scope).await
        };
        let drops_while_ctx_alive = OVERRIDE_DROPS.with(Cell::get);
        drop(ctx);
        let drops_after_ctx_drop = OVERRIDE_DROPS.with(Cell::get);
        (outcome, drops_while_ctx_alive, drops_after_ctx_drop)
    });
    assert_eq!(
        outcome.status(),
        ScenarioStatus::Passed,
        "every suspension must be resumed before the override is returned: {outcome}",
    );
    assert_eq!(
        drops_while_ctx_alive, 1,
        "scope cleanup must drop the step-returned override before the context drops",
    );
    assert_eq!(
        drops_after_ctx_drop, 1,
        "dropping the context afterwards must not drop the override a second time",
    );
}

/// Negative control: without scope cleanup the override survives until `ctx`
/// drops, which is exactly what the multi-poll assertion above rejects.
#[test]
fn a_context_dropped_without_scope_cleanup_defers_the_override_drop() {
    OVERRIDE_DROPS.with(|count| count.set(0));
    let mut ctx = StepContext::default();
    ctx.insert("override_probe", &OVERRIDE_FIXTURE);
    let inserted = ctx.insert_value(Box::new(OverrideProbe));
    assert!(
        matches!(inserted, rstest_bdd::InsertOutcome::Inserted(None)),
        "the override must be recorded against the unique OverrideProbe fixture",
    );
    assert_eq!(
        OVERRIDE_DROPS.with(Cell::get),
        0,
        "the override must still be alive while the context is alive",
    );
    drop(ctx);
    assert_eq!(
        OVERRIDE_DROPS.with(Cell::get),
        1,
        "without a scope the override drops only when the context drops",
    );
}
