"""Standalone canary sources and feature files for the qualification matrix.

Each constant is the full source of a consumer binary or the Gherkin feature
file it reads. They are kept apart from :mod:`release_cases` so the matrix
stays a small declarative table and the canaries can be reviewed as what a
user would write: the prelude scenario from the prelude fixture, the Tokio
reminders scenario, and the GPUI harness attributes.
"""

#: The scenario run through `rstest_bdd::prelude` with default features.
_PRELUDE_SCENARIO_BODY = """\
use rstest::fixture;
use rstest_bdd::prelude::*;

#[derive(Debug, Default, ScenarioState)]
struct Counter {
    value: Slot<u32>,
}

#[allow(
    unused_braces,
    reason = "fixture macro expansion adds a redundant block around expression bodies"
)]
#[fixture]
fn counter() -> Counter { Counter::default() }

#[given("a counter starting at {start:u32}")]
fn counter_starting_at(counter: &Counter, start: u32) { counter.value.set(start); }

#[when("I add {amount:u32} to the counter")]
fn add_to_counter(counter: &Counter, amount: u32) {
    counter
        .value
        .set(counter.value.get().map_or(amount, |total| total + amount));
}

#[then("the counter reads {expected:u32}")]
fn counter_reads(counter: &Counter, expected: u32) {
    assert_eq!(
        counter.value.get(),
        Some(expected),
        "the counter should read the expected total"
    );
}

#[scenario(
    path = "features/counter.feature",
    name = "Counting up from zero"
)]
fn counting_up_from_zero(#[from(counter)] _counter: Counter) {}
"""

PRELUDE_SCENARIO = (
    _PRELUDE_SCENARIO_BODY
    + """\
fn main() {
    let _ = counter_reads;
    let _ = add_to_counter;
}
"""
)

#: The feature file the prelude scenario reads.
PRELUDE_FEATURE = """\
Feature: Counting through the prelude

  Scenario: Counting up from zero
    Given a counter starting at 0
    When I add 2 to the counter
    Then the counter reads 2
"""

#: A diagnostics canary: the `diagnostics` feature is on by default.
DIAGNOSTICS_CANARY = """\
fn main() {
    assert!(
        rstest_bdd::diagnostics_enabled(),
        "default features should enable diagnostics"
    );
}
"""

#: `default-features = false` scenario canary: the prelude scenario still runs
#: while the default `diagnostics` feature is compiled out.
NODEFAULT_CANARY = (
    _PRELUDE_SCENARIO_BODY
    + """\
fn main() {
    let _ = counter_reads;
    let _ = add_to_counter;
    assert!(
        !rstest_bdd::diagnostics_enabled(),
        "default features = false should disable diagnostics"
    );
}
"""
)

#: Macro compile-time validation selection with valid steps.
MACROS_CTV_CANARY = """\
use rstest::fixture;
use rstest_bdd_macros::{given, scenario, then, when};

#[derive(Debug, Default)]
struct State {
    total: u32,
}

#[allow(
    unused_braces,
    reason = "fixture macro expansion adds a redundant block around expression bodies"
)]
#[fixture]
fn state() -> State { State::default() }

#[given("a valid step")]
fn a_valid_step(state: &State) {
    state.total.to_string();
}

#[when("another valid step runs")]
fn another_valid_step(state: &State) {
    assert_eq!(state.total, 0, "fresh state should start at zero");
}

#[then("the scenario passes")]
fn the_scenario_passes(state: &State) {
    assert_eq!(state.total, 0, "the scenario should not change state");
}

#[scenario(
    path = "features/macros.feature",
    name = "Valid steps under compile-time validation"
)]
fn valid_steps_under_ctv(#[from(state)] _state: State) {}

fn main() {
    the_scenario_passes;
}
"""

#: Feature file for the macro cases.
MACROS_FEATURE = """\
Feature: Macro validation

  Scenario: Valid steps under compile-time validation
    Given a valid step
    When another valid step runs
    Then the scenario passes
"""

#: Tokio scenario using `TokioHarness` and `#[harness_context]`, modelled on the
#: reminders example's awaited steps.
TOKIO_SCENARIO = """\
use rstest::fixture;
use rstest_bdd::prelude::*;
use rstest_bdd_harness_tokio::{TokioHarness, TokioTestContext};

#[derive(Debug, Default)]
struct Reminders {
    count: u32,
}

#[allow(
    unused_braces,
    reason = "fixture macro expansion adds a redundant block around expression bodies"
)]
#[fixture]
fn reminders() -> Reminders { Reminders::default() }

#[given("a reminder service")]
fn a_reminder_service(reminders: &Reminders) {
    assert_eq!(reminders.count, 0, "a new service has no reminders");
}

#[when("I schedule a reminder")]
async fn schedule_a_reminder(reminders: &mut Reminders) {
    tokio::task::yield_now().await;
    reminders.count += 1;
}

#[when("I reach the harness context through the marker")]
fn reach_context(#[harness_context] context: &TokioTestContext) {
    assert_eq!(
        context.handle().id(),
        tokio::runtime::Handle::current().id(),
        "marker-reached harness context must expose the active runtime handle"
    );
}

#[then("the pending reminder count is {expected:u32}")]
async fn pending_reminder_count(reminders: &Reminders, expected: u32) {
    assert_eq!(
        reminders.count, expected,
        "pending reminder count should match the scheduled total"
    );
}

#[scenario(
    path = "features/tokio.feature",
    name = "Scheduling a reminder queues it for later delivery",
    harness = TokioHarness,
)]
fn queues_a_scheduled_reminder(#[from(reminders)] _reminders: Reminders) {}

fn main() {
    reach_context;
    pending_reminder_count;
}
"""

TOKIO_FEATURE = """\
Feature: Tokio reminders

  Scenario: Scheduling a reminder queues it for later delivery
    Given a reminder service
    When I schedule a reminder
    When I reach the harness context through the marker
    Then the pending reminder count is 1
"""

#: Harness `test-support` selection canary: the optional metadata graph becomes
#: visible, so a fresh resolver-2 consumer must still stay at the 1.88 floor.
HARNESS_TEST_SUPPORT_CANARY = """\
use rstest_bdd_harness::StdHarness;

fn main() {
    let _ = std::any::type_name::<StdHarness>();
    let _ = rstest_bdd_harness::binary_test_support::target_directory_of(
        std::path::Path::new("."),
    );
}
"""

#: Minimal direct canaries for patterns, policy and macros packages.
PATTERNS_POLICY_CANARY = """\
fn main() {
    let regex = rstest_bdd_patterns::compile_regex_from_pattern("a {value}")
        .unwrap_or_else(|e| panic!("pattern should compile: {e}"));
    assert!(regex.is_match("a 1"), "pattern should match a placeholder value");
    let _ = rstest_bdd_policy::RuntimeMode::default();
}
"""

#: GPUI adapter consumer using the published attribute policy shape.
GPUI_CANARY = """\
use rstest::fixture;
use rstest_bdd_macros::{given, scenario, then, when};

#[fixture]
fn gpui_context() {}

#[given("a GPUI window is opened")]
fn a_gpui_window_is_opened() {}

#[when("the view is updated")]
fn the_view_is_updated() {}

#[then("the view reflects the update")]
fn the_view_reflects_the_update() {}

#[scenario(
    path = "features/gpui.feature",
    name = "Compiling a GPUI scenario",
    harness = rstest_bdd_harness_gpui::GpuiHarness,
)]
fn compiling_a_gpui_scenario(#[from(gpui_context)] _: ()) {}

fn main() {
    the_view_reflects_the_update;
}
"""

GPUI_FEATURE = """\
Feature: GPUI scenarios

  Scenario: Compiling a GPUI scenario
    Given a GPUI window is opened
    When the view is updated
    Then the view reflects the update
"""

#: The CLI is built as a workspace member rather than a canary root.
CLI_CANARY = """\
fn main() {
    panic!("the cli case builds the packaged cargo-bdd binary, not this canary");
}
"""
