//! Unit tests for scenario metadata and runner primitives.

use std::{
    cell::Cell,
    future::Future,
    panic::{AssertUnwindSafe, catch_unwind},
    pin::{Pin, pin},
    rc::Rc,
    task::{Context, Poll, Waker},
};

use super::{ScenarioMetadata, ScenarioRunRequest, ScenarioRunner};
use crate::RunMode;

#[test]
fn metadata_default_is_unknown() {
    let metadata = ScenarioMetadata::default();
    assert_eq!(metadata.feature_path(), "<unknown>");
    assert_eq!(metadata.scenario_name(), "<unknown>");
    assert_eq!(metadata.scenario_line(), 1);
    assert_eq!(metadata.tags(), Vec::<String>::new());
}

#[test]
fn scenario_runner_executes_closure() {
    let flag = Rc::new(Cell::new(false));
    let flag_clone = Rc::clone(&flag);
    let runner = ScenarioRunner::new_without_context(move || {
        flag_clone.set(true);
        7
    });
    assert_eq!(runner.run_without_context(), 7);
    assert!(flag.get());
}

#[test]
fn scenario_runner_supports_non_static_borrows() {
    let value = 42;
    let runner = ScenarioRunner::new_without_context(|| value);
    assert_eq!(runner.run_without_context(), 42);
}

#[test]
fn scenario_runner_passes_context_to_closure() {
    let runner = ScenarioRunner::new(|context: u32| context + 1);
    assert_eq!(runner.run(41), 42);
}

#[test]
fn request_exposes_metadata_and_runs() {
    let request = ScenarioRunRequest::new_without_context(
        ScenarioMetadata::new(
            "tests/features/auth.feature",
            "Login succeeds",
            17,
            vec!["@smoke".to_owned(), "@fast".to_owned()],
        ),
        || 11,
    );
    assert_eq!(request.metadata().scenario_name(), "Login succeeds");
    assert_eq!(request.metadata().scenario_line(), 17);
    assert_eq!(request.run_without_context(), 11);
}

#[test]
fn request_without_context_constructor_executes_runner() {
    let request = ScenarioRunRequest::new_without_context(ScenarioMetadata::default(), || 5 + 6);
    assert_eq!(request.run_without_context(), 11);
}

/// A future that suspends `remaining` times before completing.
struct Suspend {
    /// How many more polls return `Pending`.
    remaining: u8,
}

impl Future for Suspend {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, task_context: &mut Context<'_>) -> Poll<()> {
        if self.remaining == 0 {
            return Poll::Ready(());
        }
        self.remaining -= 1;
        task_context.waker().wake_by_ref();
        Poll::Pending
    }
}

/// Polls `future` to completion, returning its output and the poll count.
fn poll_to_completion<T>(future: impl Future<Output = T>) -> (T, u8) {
    let mut future = pin!(future);
    let mut task_context = Context::from_waker(Waker::noop());
    let mut polls = 0u8;
    loop {
        polls += 1;
        if let Poll::Ready(output) = future.as_mut().poll(&mut task_context) {
            return (output, polls);
        }
        assert!(polls < 16, "the future should complete within 16 polls");
    }
}

/// An async body that suspends twice only when the harness awaits it.
fn mode_aware_runner<'a>() -> ScenarioRunner<'a, u32, (u32, RunMode)> {
    ScenarioRunner::new_async(|context: u32, mode: RunMode| async move {
        if mode.is_async() {
            Suspend { remaining: 2 }.await;
        }
        (context, mode)
    })
}

#[test]
fn run_drives_an_async_body_in_blocking_mode() {
    assert_eq!(
        mode_aware_runner().run(7),
        (7, RunMode::Blocking),
        "the blocking path should report the blocking mode to the body"
    );
}

#[test]
fn run_async_resumes_an_async_body_until_it_completes() {
    let (output, polls) = poll_to_completion(mode_aware_runner().run_async(7));
    assert_eq!(
        output,
        (7, RunMode::Async),
        "the awaited path should report the async mode to the body"
    );
    assert_eq!(
        polls, 3,
        "two suspensions should take three polls, proving the body was resumed"
    );
}

#[test]
fn run_async_completes_a_blocking_body_on_the_first_poll() {
    let runner = ScenarioRunner::new(|context: u32| context + 1);
    let (output, polls) = poll_to_completion(runner.run_async(41));
    assert_eq!(output, 42, "the blocking body should receive the context");
    assert_eq!(polls, 1, "a blocking body should never suspend");
}

#[test]
fn run_async_does_not_start_the_body_until_polled() {
    let started = Rc::new(Cell::new(false));
    let started_clone = Rc::clone(&started);
    let runner = ScenarioRunner::new(move |(): ()| started_clone.set(true));
    let future = runner.run_async(());
    assert!(
        !started.get(),
        "the body must wait for the harness's executor to poll it"
    );
    poll_to_completion(future);
    assert!(started.get(), "polling the future should run the body");
}

#[test]
fn run_panics_when_an_async_body_suspends_in_blocking_mode() {
    let runner = ScenarioRunner::new_async(|(): (), _mode: RunMode| Suspend { remaining: 1 });
    let outcome = catch_unwind(AssertUnwindSafe(|| runner.run(())));
    let Err(payload) = outcome else {
        panic!("a body that suspends on the blocking path should panic");
    };
    let message = payload.downcast_ref::<&str>().copied().unwrap_or_default();
    assert!(
        message.contains("must await `run_async` instead"),
        "the panic should direct the harness author to `run_async`, got: {message}"
    );
}

#[test]
fn request_run_async_forwards_to_the_runner() {
    let request = ScenarioRunRequest::new(ScenarioMetadata::default(), mode_aware_runner());
    let (output, _polls) = poll_to_completion(request.run_async(3));
    assert_eq!(
        output,
        (3, RunMode::Async),
        "the request should drive its runner through the awaited path"
    );
}
