//! Behavioural tests for block-local `Examples:` headers.
//!
//! The stock feature declares two blocks with reordered columns and an unused
//! `note` column. Both macros must produce one case per row: `#[scenario]`
//! through named Rust parameters, and `scenarios!` without synthesizing any.
//! The empty-block fixture proves a tableless or header-only block in any
//! position neither emits a case nor hides a populated sibling.

use rstest::fixture;
use rstest_bdd::Slot;
use rstest_bdd_macros::{ScenarioState, given, scenario, scenarios, then, when};

/// Scenario-scoped observations shared by the stock steps.
#[derive(Default, ScenarioState)]
struct StockState {
    /// Units recorded by the `Given` step.
    count: Slot<u32>,
    /// Item recorded by the `Given` step.
    item: Slot<String>,
    /// doc string recorded by the `When` step.
    note: Slot<String>,
    /// Data table recorded by the `When` step.
    table: Slot<Vec<Vec<String>>>,
}

/// Fixture backing `StockState`.
#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn stock_state() -> StockState { StockState::default() }

/// Record the substituted count and item from the step text.
#[given("there are {count} units of \"{item}\"")]
fn record_stock(stock_state: &StockState, count: u32, item: String) {
    stock_state.count.set(count);
    stock_state.item.set(item);
}

/// Record the substituted doc string.
#[when("the supplier adds a note:")]
fn record_note(stock_state: &StockState, docstring: String) { stock_state.note.set(docstring); }

/// Record the substituted data table.
#[when("the stock table records:")]
fn record_table(stock_state: &StockState, datatable: Vec<Vec<String>>) {
    stock_state.table.set(datatable);
}

/// The recorded pair must be one of the two expected rows.
fn recorded_pair(stock_state: &StockState) -> (u32, String) {
    let Some(count) = stock_state.count.get() else {
        panic!("the Given step should record a count");
    };
    let Some(item) = stock_state.item.get() else {
        panic!("the Given step should record an item");
    };
    (count, item)
}

/// Assert the pair is one the feature declares.
fn assert_declared_pair(pair: &(u32, String)) {
    let is_declared = matches!(pair, (2, item) if item.as_str() == "apples")
        || matches!(pair, (3, item) if item.as_str() == "pears");
    assert!(is_declared, "unexpected stock pair: {pair:?}");
}

/// The doc string and table must agree with the pair from the block.
#[then("the delivery is accepted")]
fn delivery_accepted(stock_state: &StockState) {
    let (count, item) = recorded_pair(stock_state);
    assert_declared_pair(&(count, item.clone()));

    let Some(note) = stock_state.note.get() else {
        panic!("the note step should record a doc string");
    };
    assert_eq!(
        note.trim(),
        format!("Order for {count} x {item}"),
        "doc string substitution should use the current block's headers",
    );

    let Some(table) = stock_state.table.get() else {
        panic!("the table step should record a data table");
    };
    assert_eq!(
        table,
        vec![
            vec!["item".to_owned(), "count".to_owned()],
            vec![item, count.to_string()],
        ],
        "data-table cell substitution should use the current block's headers",
    );
}

/// Only the populated sibling may produce a case, and without extras.
#[then("the delivery is accepted without extras")]
fn delivery_accepted_without_extras(stock_state: &StockState) {
    let (count, item) = recorded_pair(stock_state);
    assert_eq!(
        (count, item.as_str()),
        (4, "figs"),
        "only the populated Examples block should emit a case",
    );
    assert!(
        stock_state.note.is_empty(),
        "the empty-block scenario declares no doc string step",
    );
    assert!(
        stock_state.table.is_empty(),
        "the empty-block scenario declares no data-table step",
    );
}

/// Handwritten binding: case values follow the Rust signature, not column order.
#[scenario(
    path = "tests/features/outline_blocks/stock.feature",
    name = "Receive stock"
)]
fn stock_outline_from_examples(
    #[from(stock_state)] stock_state: StockState,
    count: String,
    item: String,
) {
    let pair = (count.as_str(), item.as_str());
    assert!(
        matches!(pair, ("2", "apples") | ("3", "pears")),
        "handwritten case parameters should bind by name: {pair:?}",
    );
}

/// Handwritten binding must ignore empty siblings around the populated block.
#[scenario(
    path = "tests/features/outline_blocks/empty_blocks.feature",
    name = "Empty siblings are ignored"
)]
fn empty_blocks_outline(#[from(stock_state)] stock_state: StockState, count: String, item: String) {
    assert_eq!(
        (count.as_str(), item.as_str()),
        ("4", "figs"),
        "the populated sibling should be the only emitted case",
    );
}

scenarios!(
    "tests/features/outline_blocks",
    fixtures = [stock_state: StockState],
);
