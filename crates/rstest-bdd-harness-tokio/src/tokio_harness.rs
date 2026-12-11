//! Tokio current-thread harness adapter for scenario execution.

use rstest_bdd_harness::{HarnessAdapter, HarnessError, HarnessResult, ScenarioRunRequest};

use crate::tokio_context::TokioTestContext;

/// Executes scenario runners inside a Tokio current-thread runtime with a
/// [`LocalSet`](tokio::task::LocalSet).
///
/// `TokioHarness` builds a new single-threaded Tokio runtime and a `LocalSet`
/// per scenario invocation, then awaits the scenario body on them through
/// [`ScenarioRunRequest::run_async`]. An `async fn` step is therefore polled
/// until it completes, exactly as any other future awaited on the runtime: a
/// step that awaits a timer, a channel, a socket, or a spawned task suspends
/// and is resumed. The runtime and `LocalSet` are active on the current
/// thread, so `tokio::runtime::Handle::current()`, `tokio::spawn`, and
/// `tokio::task::spawn_local` are all available inside step functions.
///
/// The harness completes work that a step explicitly awaits; it does not wait
/// for detached tasks. After the scenario body returns, the harness performs a
/// single `tokio::task::yield_now().await` tick before returning. This is
/// enough to drive simple `spawn_local` tasks that complete in one poll, but
/// it is not a drain of the `LocalSet` queue: a detached task that needs
/// further wake-ups may still be pending when `TokioHarness::run` returns, and
/// is dropped with the runtime. Await a task's `JoinHandle` inside a step when
/// its completion is part of the scenario.
///
/// # Examples
///
/// ```
/// use rstest_bdd_harness::{
///     HarnessAdapter,
///     ScenarioMetadata,
///     ScenarioRunRequest,
///     ScenarioRunner,
/// };
/// use rstest_bdd_harness_tokio::{TokioHarness, TokioTestContext};
///
/// let request = ScenarioRunRequest::new(
///     ScenarioMetadata::new("tests/features/demo.feature", "Async scenario", 5, vec![]),
///     ScenarioRunner::new(|_context: TokioTestContext| 2 + 2),
/// );
/// let harness = TokioHarness::new();
/// assert_eq!(
///     harness.run(request).expect("tokio harness should not fail"),
///     4
/// );
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct TokioHarness;

impl TokioHarness {
    /// Creates a new Tokio harness instance.
    #[must_use]
    pub const fn new() -> Self { Self }
}

impl HarnessAdapter for TokioHarness {
    type Context = TokioTestContext;

    fn run<T>(&self, request: ScenarioRunRequest<'_, TokioTestContext, T>) -> HarnessResult<T> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(HarnessError::RuntimeBuildFailed)?;
        let local_set = tokio::task::LocalSet::new();
        Ok(local_set.block_on(&runtime, async {
            let context = TokioTestContext::from_current();
            // Awaiting the body keeps the native async step path authoritative:
            // a step that suspends is resumed by this runtime rather than
            // polled once from synchronous code.
            let result = request.run_async(context).await;
            // Run one cooperative tick so tasks queued via `spawn_local` can
            // make progress. This is intentionally a single tick rather than a
            // `LocalSet` drain: detached tasks are the caller's to complete.
            tokio::task::yield_now().await;
            result
        }))
    }
}

#[cfg(test)]
mod tests {
    //! Unit tests for the Tokio current-thread harness.

    use rstest::{fixture, rstest};
    use rstest_bdd_harness::{
        HarnessAdapter,
        ScenarioMetadata,
        ScenarioRunRequest,
        ScenarioRunner,
    };

    use super::{TokioHarness, TokioTestContext};

    #[rstest_bdd_test_macros::allow_fixture_expansion_lints]
    #[fixture]
    fn harness() -> TokioHarness { TokioHarness::new() }

    /// Run a scenario request and panic if the harness reports an error.
    fn run_expecting_ok<T>(
        harness: TokioHarness,
        request: ScenarioRunRequest<'_, TokioTestContext, T>,
    ) -> T {
        match harness.run(request) {
            Ok(result) => result,
            Err(err) => panic!("tokio harness should not fail: {err}"),
        }
    }

    #[rstest]
    fn tokio_harness_runs_request(harness: TokioHarness) {
        let request = ScenarioRunRequest::new(
            ScenarioMetadata::new(
                "tests/features/simple.feature",
                "Runs in Tokio",
                4,
                vec!["@async".to_owned()],
            ),
            ScenarioRunner::new(|_context: TokioTestContext| 21 * 2),
        );
        let result = run_expecting_ok(harness, request);
        assert_eq!(result, 42);
    }

    #[rstest]
    fn tokio_runtime_is_active_during_run(harness: TokioHarness) {
        let request = ScenarioRunRequest::new(
            ScenarioMetadata::default(),
            ScenarioRunner::new(|_context: TokioTestContext| {
                // Panics if no Tokio runtime is active on the current thread.
                let _handle = tokio::runtime::Handle::current();
                true
            }),
        );
        let result = run_expecting_ok(harness, request);
        assert!(result);
    }
}
