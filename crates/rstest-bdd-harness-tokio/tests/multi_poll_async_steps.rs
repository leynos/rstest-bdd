//! Behavioural tests for `async fn` steps that suspend under `TokioHarness`.
//!
//! Every asynchronous step here returns `Pending` at least once before it
//! completes: it yields, sleeps on a timer, receives from a channel, or awaits
//! a spawned task. A step that completed on its first poll would pass whether
//! or not the harness resumed suspended steps, so each scenario also asserts
//! an effect that only exists after a resumption.

use std::time::Duration;

use rstest::fixture;
use rstest_bdd_harness_tokio::TokioTestContext;
use rstest_bdd_macros::{given, scenarios, then, when};
use tokio::{
    runtime::Handle,
    sync::mpsc,
    task::{JoinError, JoinHandle},
    time::Instant,
};

/// How long the timer scenario sleeps.
const TIMER_DELAY: Duration = Duration::from_millis(20);

/// State shared by the steps of one scenario.
#[derive(Default)]
struct World {
    /// One entry per synchronous step run and per resumption of an async step.
    progress: Vec<&'static str>,
    /// How long the timer step was suspended.
    slept_for: Option<Duration>,
    /// The receiving end of the channel a spawned task feeds.
    receiver: Option<mpsc::Receiver<u32>>,
    /// The values received from the channel, in arrival order.
    received: Vec<u32>,
    /// A task spawned by an earlier step for a later step to await.
    task: Option<JoinHandle<u32>>,
    /// The output of the awaited task.
    task_output: Option<u32>,
    /// The runtime observed before and after a suspension.
    observed_runtimes: Vec<tokio::runtime::Id>,
    /// The runtime the harness reported through its context.
    harness_runtime: Option<tokio::runtime::Id>,
}

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn world() -> World { World::default() }

#[given("a world that records async progress")]
fn a_world_that_records_async_progress(world: &World) {
    assert!(
        world.progress.is_empty(),
        "each scenario should start with an empty progress log"
    );
}

#[when("a synchronous step records progress")]
fn a_synchronous_step_records_progress(world: &mut World) { world.progress.push("sync"); }

#[when(expr = "an async step yields {times} times")]
async fn an_async_step_yields(world: &mut World, times: usize) {
    for _ in 0..times {
        tokio::task::yield_now().await;
        world.progress.push("resumed");
    }
}

#[then(expr = "the step was resumed {times} times")]
fn the_step_was_resumed(world: &World, times: usize) {
    assert_eq!(
        world.progress,
        vec!["resumed"; times],
        "each yield should be followed by exactly one resumption"
    );
}

#[then("the progress log interleaves the synchronous and resumed entries")]
fn the_progress_log_interleaves(world: &World) {
    assert_eq!(
        world.progress,
        ["sync", "resumed", "resumed", "sync"],
        "synchronous and asynchronous steps should run in feature order"
    );
}

#[when("an async step sleeps on a Tokio timer")]
async fn an_async_step_sleeps_on_a_tokio_timer(world: &mut World) {
    let started = Instant::now();
    tokio::time::sleep(TIMER_DELAY).await;
    world.slept_for = Some(started.elapsed());
}

#[then("the timer elapsed")]
fn the_timer_elapsed(world: &World) {
    let Some(slept_for) = world.slept_for else {
        panic!("the timer step should have recorded how long it slept");
    };
    assert!(
        slept_for >= TIMER_DELAY,
        "the step should resume only after the timer fires, but it slept for {slept_for:?}"
    );
}

#[given(expr = "a spawned task that sends {count} values through a channel")]
fn a_spawned_task_that_sends_values(world: &mut World, count: u32) {
    let (sender, receiver) = mpsc::channel(1);
    // The task is detached deliberately: the scenario observes it only
    // through the channel, which closes when the task finishes.
    drop(tokio::spawn(async move {
        for value in 1..=count {
            tokio::task::yield_now().await;
            if sender.send(value).await.is_err() {
                return;
            }
        }
    }));
    world.receiver = Some(receiver);
}

#[when("an async step receives every value from the channel")]
async fn an_async_step_receives_every_value(world: &mut World) {
    let Some(mut receiver) = world.receiver.take() else {
        panic!("an earlier step should have created the channel");
    };
    while let Some(value) = receiver.recv().await {
        world.received.push(value);
    }
}

#[then(expr = "the channel delivered {count} values in order")]
fn the_channel_delivered_values_in_order(world: &World, count: u32) {
    assert_eq!(
        world.received,
        (1..=count).collect::<Vec<_>>(),
        "the step should stay suspended until the sender closes the channel"
    );
}

#[given(expr = "a spawned task that yields before returning {output}")]
fn a_spawned_task_that_yields_before_returning(world: &mut World, output: u32) {
    world.task = Some(tokio::spawn(async move {
        tokio::task::yield_now().await;
        output
    }));
}

#[when("an async step awaits the spawned task")]
async fn an_async_step_awaits_the_spawned_task(world: &mut World) -> Result<(), JoinError> {
    let Some(task) = world.task.take() else {
        panic!("an earlier step should have spawned the task");
    };
    // A task spawned in an earlier step can finish only if this step is
    // resumed by the runtime that owns it, so its output proves that one
    // harness runtime drives every step.
    world.task_output = Some(task.await?);
    Ok(())
}

#[then(expr = "the awaited task returned {output}")]
fn the_awaited_task_returned(world: &World, output: u32) {
    assert_eq!(
        world.task_output,
        Some(output),
        "the awaited task should have run to completion on the harness runtime"
    );
}

#[when("an async step notes its runtime before and after suspending")]
async fn an_async_step_notes_its_runtime(
    #[from(rstest_bdd_harness_context)] context: &TokioTestContext,
    world: &mut World,
) {
    world.harness_runtime = Some(context.handle().id());
    world.observed_runtimes.push(Handle::current().id());
    tokio::task::yield_now().await;
    world.observed_runtimes.push(Handle::current().id());
    // `spawn_local` panics outside the harness's `LocalSet`, so reaching the
    // next line shows the resumed step is still inside it.
    drop(tokio::task::spawn_local(async {}));
}

#[then("both observations name the harness runtime")]
fn both_observations_name_the_harness_runtime(world: &World) {
    let Some(harness_runtime) = world.harness_runtime else {
        panic!("the step should have recorded the harness runtime");
    };
    assert_eq!(
        world.observed_runtimes,
        [harness_runtime, harness_runtime],
        concat!(
            "a step must run on the harness runtime before and after it suspends; a second ",
            "runtime would mean one was nested inside the harness",
        )
    );
}

scenarios!(
    "tests/features/multi_poll_async_steps.feature",
    harness = rstest_bdd_harness_tokio::TokioHarness,
    fixtures = [world: World],
);
