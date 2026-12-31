//! INV-multipoll under `TokioHarness`: a yielding async step runs every poll
//! and the scenario's cleanup drop count matches one cleanup.
//!
//! The feature's `@ignore`d callable scenario is driven by hand — the same
//! pattern `async_semantic_behaviour.rs` uses — so an assertion after the run
//! can observe the cleanup fixture's drop count, which is only final once the
//! scenario's fixtures have been dropped.
//!
//! # Why the counter is per-run
//!
//! The scenario runs a `tokio::test` current-thread runtime on this thread, so
//! the thread-local counts the drops of exactly the run that test drove.

use std::cell::RefCell;

use rstest::fixture;
use rstest_bdd_macros::{given, scenario, then, when};

thread_local! {
    /// How many times the cleanup probe has been dropped on this thread.
    static DROPS: RefCell<usize> = const { RefCell::new(0) };

    /// How many times the yielding step has been resumed on this thread.
    static RESUMES: RefCell<usize> = const { RefCell::new(0) };
}

/// A fixture whose drop increments the per-thread drop counter.
#[derive(Debug)]
struct CleanupProbe;

impl Drop for CleanupProbe {
    fn drop(&mut self) { DROPS.with(|count| *count.borrow_mut() += 1); }
}

/// A fixture factory for the cleanup probe.
#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn cleanup_probe() -> CleanupProbe { CleanupProbe }

/// Clear both per-thread counters.
#[given("the multipoll counters are zero")]
fn the_multipoll_counters_are_zero() {
    DROPS.with(|count| *count.borrow_mut() = 0);
    RESUMES.with(|count| *count.borrow_mut() = 0);
}

/// A step that declares the cleanup probe so it is created and later dropped.
#[given("a cleanup probe is held")]
fn a_cleanup_probe_is_held(#[from(cleanup_probe)] _probe: &CleanupProbe) {}

/// An `Async`-mode step that yields three times before completing.
#[when("an async step yields 3 times")]
async fn a_yielding_async_step() {
    for _ in 0..3 {
        tokio::task::yield_now().await;
        RESUMES.with(|count| *count.borrow_mut() += 1);
    }
}

/// Assert every suspension was resumed.
#[then("the async step was resumed 3 times")]
fn the_async_step_was_resumed_three_times() {
    assert_eq!(
        RESUMES.with(|count| *count.borrow()),
        3,
        "the step must have been resumed exactly as many times as it yielded",
    );
}

#[scenario(
    path = "tests/features/multi_poll_cleanup.feature",
    name = "A yielding async step drops its cleanup fixture once",
    harness = rstest_bdd_harness_tokio::TokioHarness,
)]
#[ignore = "exercised by the multipoll cleanup test"]
fn multipoll_cleanup_scenario(#[from(cleanup_probe)] _probe: CleanupProbe) {}

/// The scenario runs all its polls, then the cleanup probe is dropped once.
#[test]
fn a_multi_poll_async_step_runs_every_poll_and_cleans_up_once() {
    multipoll_cleanup_scenario();
    assert_eq!(
        DROPS.with(|count| *count.borrow()),
        1,
        "the cleanup probe must be dropped exactly once when the scenario ends",
    );
}
