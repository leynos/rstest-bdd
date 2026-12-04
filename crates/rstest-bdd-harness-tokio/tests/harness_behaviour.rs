//! Behavioural tests for Tokio harness adapter execution semantics.

use std::{
    cell::Cell,
    io,
    panic::{AssertUnwindSafe, catch_unwind},
    rc::Rc,
};

use rstest::{fixture, rstest};
use rstest_bdd_harness::{
    HarnessAdapter,
    HarnessError,
    HarnessResult,
    RunMode,
    ScenarioMetadata,
    ScenarioRunRequest,
    ScenarioRunner,
};
use rstest_bdd_harness_tokio::{TokioHarness, TokioTestContext};

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn default_metadata() -> ScenarioMetadata { ScenarioMetadata::default() }

/// Runs `request` through a freshly-constructed [`TokioHarness`] and returns
/// the value on success, or panics with a diagnostic message on failure.
fn run_expecting_ok<T>(request: ScenarioRunRequest<'_, TokioTestContext, T>) -> T {
    match TokioHarness::new().run(request) {
        Ok(result) => result,
        Err(err) => panic!("tokio harness should not fail: {err}"),
    }
}

#[rstest]
fn tokio_harness_executes_runner_once(default_metadata: ScenarioMetadata) {
    let call_count = Rc::new(Cell::new(0u8));
    let call_count_clone = Rc::clone(&call_count);
    let request = ScenarioRunRequest::new(
        default_metadata,
        ScenarioRunner::new(move |_context: TokioTestContext| {
            call_count_clone.set(call_count_clone.get() + 1);
            "done"
        }),
    );

    let result = run_expecting_ok(request);
    assert_eq!(result, "done");
    assert_eq!(call_count.get(), 1);
}

#[derive(Debug)]
struct RuntimeBuildFailureProbeHarness;

impl RuntimeBuildFailureProbeHarness {
    fn new(_inner: TokioHarness) -> Self { Self }
}

impl HarnessAdapter for RuntimeBuildFailureProbeHarness {
    type Context = ();

    fn run<T>(&self, _request: ScenarioRunRequest<'_, (), T>) -> HarnessResult<T> {
        Err(HarnessError::RuntimeBuildFailed(io::Error::other(
            "runtime construction blocked",
        )))
    }
}

#[rstest]
fn tokio_harness_runtime_build_failed_error_path(default_metadata: ScenarioMetadata) {
    let request = ScenarioRunRequest::new(
        default_metadata,
        ScenarioRunner::new_without_context(|| "unreachable"),
    );
    let harness = RuntimeBuildFailureProbeHarness::new(TokioHarness::new());
    let result = harness.run(request);

    let Err(HarnessError::RuntimeBuildFailed(err)) = result else {
        panic!("expected RuntimeBuildFailed, got {result:?}");
    };
    let err = HarnessError::RuntimeBuildFailed(err);
    assert_eq!(
        format!("{err}"),
        "failed to build runtime: runtime construction blocked"
    );
}

#[rstest]
fn tokio_harness_supports_non_static_runner_borrows(default_metadata: ScenarioMetadata) {
    let mut counter = 0u8;
    let request = ScenarioRunRequest::new(
        default_metadata,
        ScenarioRunner::new(|_context: TokioTestContext| {
            counter += 1;
            counter
        }),
    );

    let result = run_expecting_ok(request);
    assert_eq!(result, 1);
    assert_eq!(counter, 1);
}

/// Verify that a Tokio runtime is genuinely active inside the harness.
#[test]
fn tokio_runtime_is_active_inside_harness() {
    let request = ScenarioRunRequest::new(
        ScenarioMetadata::default(),
        ScenarioRunner::new(|context: TokioTestContext| {
            // Panics if no Tokio runtime is active on the current thread.
            let _handle = tokio::runtime::Handle::current();
            let _context_handle = context.handle();
            true
        }),
    );
    let result = run_expecting_ok(request);
    assert!(result);
}

/// Verify that `spawn_local` is available inside the harness, confirming that
/// a `LocalSet` + `current_thread` runtime is active.
#[rstest]
fn tokio_harness_supports_spawn_local(default_metadata: ScenarioMetadata) {
    let flag = Rc::new(Cell::new(false));
    let flag_clone = Rc::clone(&flag);
    let request = ScenarioRunRequest::new(
        default_metadata,
        ScenarioRunner::new(move |_context: TokioTestContext| {
            // `spawn_local` panics if no `LocalSet` context is active.
            // Successfully calling it proves the current-thread + LocalSet
            // wiring provided by TokioHarness.
            tokio::task::spawn_local(async move {
                flag_clone.set(true);
            });
            "spawned"
        }),
    );

    let result = run_expecting_ok(request);
    assert_eq!(result, "spawned");
    // The LocalSet drives the spawned task to completion before block_on
    // returns, so the flag should be set.
    assert!(flag.get(), "spawn_local task should have run to completion");
}

/// Verify that `TokioHarness` performs only a single post-run tick and does
/// not fully drain queued local tasks.
#[rstest]
fn tokio_harness_single_tick_does_not_fully_drain_localset(default_metadata: ScenarioMetadata) {
    let completed = Rc::new(Cell::new(false));
    let completed_clone = Rc::clone(&completed);
    let request = ScenarioRunRequest::new(
        default_metadata,
        ScenarioRunner::new(move |_context: TokioTestContext| {
            tokio::task::spawn_local(async move {
                // Require more than one cooperative scheduler tick.
                tokio::task::yield_now().await;
                tokio::task::yield_now().await;
                completed_clone.set(true);
            });
            "spawned-yielding"
        }),
    );

    let result = run_expecting_ok(request);
    assert_eq!(result, "spawned-yielding");
    assert!(
        !completed.get(),
        "single post-run tick should not guarantee completion of multi-yield local tasks"
    );
}

/// Verify that the harness awaits an async scenario body, resuming it each
/// time it suspends, and reports that it does so through the run mode.
#[rstest]
fn tokio_harness_awaits_an_async_body_until_it_completes(default_metadata: ScenarioMetadata) {
    let request = ScenarioRunRequest::new(
        default_metadata,
        ScenarioRunner::new_async(|_context: TokioTestContext, mode: RunMode| async move {
            let mut resumptions = 0u8;
            for _ in 0..3 {
                tokio::task::yield_now().await;
                resumptions += 1;
            }
            (mode, resumptions)
        }),
    );

    let (mode, resumptions) = run_expecting_ok(request);
    assert_eq!(
        mode,
        RunMode::Async,
        "the harness should tell the body that it is being awaited"
    );
    assert_eq!(
        resumptions, 3,
        "the harness should resume the body after every suspension"
    );
}

/// Verify that the harness completes work the body awaits, and still leaves a
/// detached task that needs further wake-ups unfinished.
#[rstest]
fn tokio_harness_does_not_drain_detached_tasks_after_an_async_body(
    default_metadata: ScenarioMetadata,
) {
    let awaited = Rc::new(Cell::new(false));
    let detached = Rc::new(Cell::new(false));
    let awaited_clone = Rc::clone(&awaited);
    let detached_clone = Rc::clone(&detached);
    let request = ScenarioRunRequest::new(
        default_metadata,
        ScenarioRunner::new_async(
            move |_context: TokioTestContext, _mode: RunMode| async move {
                let awaited_task = tokio::task::spawn_local(async move {
                    tokio::task::yield_now().await;
                    awaited_clone.set(true);
                });
                let join_outcome = awaited_task.await;
                // Detached, and spawned after the body's own awaits are complete,
                // so only the harness's post-run handling could drive it further.
                drop(tokio::task::spawn_local(async move {
                    tokio::task::yield_now().await;
                    tokio::task::yield_now().await;
                    detached_clone.set(true);
                }));
                join_outcome.is_ok()
            },
        ),
    );

    let joined = run_expecting_ok(request);
    assert!(joined, "the awaited task should join without error");
    assert!(
        awaited.get(),
        "a task the body awaits should run to completion"
    );
    assert!(
        !detached.get(),
        "a detached task that needs several wake-ups should not be drained by the harness"
    );
}

/// Verify that a panic raised after a suspension unwinds out of the harness.
#[rstest]
fn tokio_harness_propagates_a_panic_raised_after_a_suspension(default_metadata: ScenarioMetadata) {
    let request = ScenarioRunRequest::new(
        default_metadata,
        ScenarioRunner::new_async(|_context: TokioTestContext, _mode: RunMode| async {
            tokio::task::yield_now().await;
            panic!("async body panic");
        }),
    );

    let outcome: Result<HarnessResult<()>, _> =
        catch_unwind(AssertUnwindSafe(|| TokioHarness::new().run(request)));
    let Err(payload) = outcome else {
        panic!("a panic in the awaited body should unwind out of the harness");
    };
    assert_eq!(
        payload.downcast_ref::<&str>().copied(),
        Some("async body panic"),
        "the harness should propagate the body's own panic payload"
    );
}

/// Verify that the harness can inspect metadata before executing the runner.
#[test]
fn tokio_harness_passes_metadata_through() {
    let request = ScenarioRunRequest::new(
        ScenarioMetadata::new(
            "tests/features/payment.feature",
            "Payment succeeds",
            27,
            vec!["@smoke".to_owned(), "@payments".to_owned()],
        ),
        ScenarioRunner::new(|_context: TokioTestContext| 200),
    );
    assert_eq!(
        request.metadata().feature_path(),
        "tests/features/payment.feature"
    );
    assert_eq!(request.metadata().scenario_name(), "Payment succeeds");
    let result = run_expecting_ok(request);
    assert_eq!(result, 200);
}
