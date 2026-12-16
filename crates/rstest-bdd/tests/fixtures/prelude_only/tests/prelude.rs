//! Complete scenarios written through `rstest_bdd::prelude` alone.
//!
//! Nothing here is imported from `rstest-bdd-macros`: the glob supplies
//! `#[given]`, `#[when]`, `#[then]`, `#[scenario]`, the `ScenarioState` derive
//! *and* the trait it implements, `Slot`, and the typed data table set
//! (`DataTable`, `DataTableRow`, `Rows`, and `DataTableError`). Those
//! trait/derive pairs are the reason the fixture exists in a crate of its own:
//! the macros resolve the runtime path from the consuming manifest through
//! `proc_macro_crate`, and only a separate manifest exercises the case users
//! are in.
//!
//! `rstest`'s `#[fixture]` is the one name imported from outside the facade.
//! It has to be: `rstest_macros` requires `rstest` in the consuming manifest
//! and panics during expansion otherwise, so re-exporting it would only make
//! `rstest` a public dependency without removing the entry.

use rstest::fixture;
use rstest_bdd::prelude::*;

/// Scenario state shared by the steps.
#[derive(Debug, Default, ScenarioState)]
struct Counter {
    /// The running total, filled by the first step.
    value: Slot<u32>,
}

// The fixture expansion wraps this expression body in a redundant block, which
// `unused_braces` reports at the braces below. Workspace test code silences
// that with `rstest_bdd_test_macros::allow_fixture_expansion_lints`, an
// unpublished crate this manifest deliberately does not name. The examples
// avoid the allowance by keeping their fixture bodies statement-shaped, so it
// is written out here; it is the only lint this fixture needs to touch.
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
    path = "tests/features/counter.feature",
    name = "Counting up from zero"
)]
fn counting_up_from_zero(#[from(counter)] _counter: Counter) {}

/// A typed row parsed from a data table in the scenario.
#[derive(Debug, PartialEq, Eq, DataTableRow)]
struct CountRow {
    count: u32,
}

/// The wrapper a step receives, proving `DataTable` and `DataTableError` are
/// as reachable through the prelude as the row derive.
#[derive(Debug, PartialEq, Eq, DataTable)]
#[datatable(row = CountRow, try_map = sum_counts)]
struct CountTotal(u32);

fn sum_counts(rows: Rows<CountRow>) -> Result<u32, DataTableError> {
    Ok(rows.iter().map(|row| row.count).sum())
}

#[given("the following counts:")]
fn following_counts(#[datatable] total: CountTotal) {
    assert_eq!(
        total.0, 3,
        "the typed table should total the two data rows"
    );
}

#[scenario(
    path = "tests/features/counter.feature",
    name = "Totalling a typed table"
)]
fn totalling_a_typed_table() {}

/// A manual parser would name the trait in a bound; the derive supplies the
/// same implementation, so this pins the prelude's trait binding rather than
/// only its derive-macro binding.
fn requires_header<T: DataTableRow>() -> bool { T::REQUIRES_HEADER }

#[test]
fn derived_rows_require_headers() {
    assert!(
        requires_header::<CountRow>(),
        "the derived row should declare that it requires a header"
    );
}