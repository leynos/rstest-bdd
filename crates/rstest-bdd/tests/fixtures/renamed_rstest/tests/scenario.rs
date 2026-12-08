//! Both scenario entry points with `rstest` renamed.
//!
//! The `#[fixture]` attribute is reached through the alias because that is the
//! only name the manifest declares. `#[scenario]` and `scenarios!` must both
//! emit `#[my_rstest::rstest]`: a hard-coded `rstest` path would fail to
//! resolve here even though the dependency itself is present. Both entry
//! points also inject the `counter` fixture through the renamed dependency.

use my_rstest::fixture;
use rstest_bdd::prelude::*;

/// Scenario state shared by the steps.
#[derive(Debug, Default, ScenarioState)]
struct Counter {
    /// The running total, filled by the first step.
    value: Slot<u32>,
}

// The fixture expansion wraps this expression body in a redundant block, which
// `unused_braces` reports at the braces below. The workspace's examples
// silence that with `rstest_bdd_test_macros::allow_fixture_expansion_lints`,
// which this standalone manifest deliberately does not name, so the allowance
// is written out here.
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
    assert_eq!(counter.value.get(), Some(expected));
}

#[scenario(
    path = "tests/features/counter.feature",
    name = "Counting up from zero"
)]
fn counting_up_from_zero(#[from(counter)] _counter: Counter) {}

scenarios!("tests/features", fixtures = [counter: Counter]);
