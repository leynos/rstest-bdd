//! The same scenario written through `rstest_bdd_macros` directly.
//!
//! This is the import shape the four examples used before they migrated to
//! `rstest_bdd::prelude`. Keeping one compiled consumer of it means the macro
//! crate's own entry point stays covered by a real downstream crate once no
//! example names it any more, and it gives the prelude fixture's manifest
//! assertion a negative control: here the macros crate *is* declared, and the
//! same reading must find it.

use rstest::fixture;
use rstest_bdd::Slot;
use rstest_bdd_macros::{ScenarioState, given, scenario, then, when};

/// Scenario state shared by the steps.
#[derive(Debug, Default, ScenarioState)]
struct Counter {
    /// The running total, filled by the first step.
    value: Slot<u32>,
}

// The fixture expansion wraps this expression body in a redundant block, which
// `unused_braces` reports at the braces below. Workspace test code silences
// that with `rstest_bdd_test_macros::allow_fixture_expansion_lints`; this
// fixture does not name that unpublished crate, and the examples avoid the
// allowance by keeping their bodies statement-shaped, so it is written out.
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

#[given("a defined step runs")]
fn defined_step_runs() {}

#[scenario(
    path = "tests/features/missing_step.feature",
    name = "Missing step reports context"
)]
#[ignore = "exercised by missing_step_reports_lookup_and_source_context"]
fn missing_step_reports_context() {}

#[test]
fn missing_step_reports_lookup_and_source_context() {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    let Err(payload) = catch_unwind(AssertUnwindSafe(missing_step_reports_context)) else {
        panic!("a scenario with an undefined step must panic when validation is disabled");
    };
    let message = rstest_bdd::localization::strip_directional_isolates(
        &rstest_bdd::panic_message(payload.as_ref()),
    );
    let expected_prefix = concat!(
        "Step not found at index 1: Given a step that has no definition ",
        "(feature: tests/features/missing_step.feature, ",
        "scenario: Missing step reports context)",
    );
    let expected_context = concat!(
        "\n  at tests/features/missing_step.feature:4",
        "\n  scenario: Missing step reports context",
        "\n  step: And a step that has no definition",
    );
    assert!(
        message.starts_with(expected_prefix),
        "the panic must retain the step-not-found lookup error: {message:?}",
    );
    assert!(
        message.ends_with(expected_context),
        "the panic must append the authored keyword and source line: {message:?}",
    );
}
