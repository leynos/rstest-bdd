//! Behavioural tests for block-local `Examples:` headers.
//!
//! The stock feature declares two blocks with reordered columns and an unused
//! `note` column. Both macros must produce exactly one case per row:
//! `#[scenario]` through named Rust parameters, and `scenarios!` without
//! synthesizing any. The empty-block fixture proves a tableless or header-only
//! block in any position neither emits a case nor hides a populated sibling,
//! and an outline with only empty blocks is skipped by bulk discovery.
//!
//! The filtered fixture proves a tag filter can drop an earlier block and
//! retain a later block with reordered headers, while the emitted case still
//! selects the right step array and exact values. Child libtest runs pin exact
//! case counts and exercise each generated case with its expected pair.

use rstest::fixture;
use rstest_bdd::Slot;
use rstest_bdd_macros::{ScenarioState, given, scenario, scenarios, then, when};

#[path = "common/outline_block_child.rs"]
mod child;

use child::{EXPECTED_PAIR_ENV, assert_case_passes, assert_exact_cases, listed_tests};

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

/// The expected pair supplied by a child libtest run, when present.
fn expected_pair_text() -> Option<String> { std::env::var(EXPECTED_PAIR_ENV).ok() }

/// Assert the pair matches a child run's expectation and is a declared row.
fn assert_declared_pair(pair: &(u32, String)) {
    if let Some(expected) = expected_pair_text() {
        assert_eq!(
            format!("{} {}", pair.0, pair.1),
            expected,
            "the executed case must observe the pair selected by libtest",
        );
    }
    let is_declared = matches!(pair, (2, item) if item.as_str() == "apples")
        || matches!(pair, (3, item) if item.as_str() == "pears");
    assert!(is_declared, "unexpected stock pair: {pair:?}");
}

/// Check the substituted `When` steps against the pair.
fn assert_delivery_details(stock_state: &StockState, count: u32, item: &str) {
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
            vec![item.to_owned(), count.to_string()],
        ],
        "data-table cell substitution should use the current block's headers",
    );
}

/// The doc string and table must agree with the pair from the block.
#[then("the delivery is accepted")]
fn delivery_accepted(stock_state: &StockState) {
    let pair = recorded_pair(stock_state);
    assert_declared_pair(&pair);
    let (count, item) = pair;
    assert_delivery_details(stock_state, count, &item);
}

/// The filtered scenario must run only the retained later block's row.
#[then("the filtered delivery is accepted")]
fn filtered_delivery_accepted(stock_state: &StockState) {
    let (count, item) = recorded_pair(stock_state);
    assert_eq!(
        (count, item.as_str()),
        (3, "pears"),
        "only the @keep later block's reordered row may execute",
    );
    assert_delivery_details(stock_state, count, &item);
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
    let _ = stock_state;
    if let Some(expected) = expected_pair_text() {
        assert_eq!(
            format!("{count} {item}"),
            expected,
            "handwritten case parameters should bind the expected row",
        );
    }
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
    let _ = stock_state;
    assert_eq!(
        (count.as_str(), item.as_str()),
        ("4", "figs"),
        "the populated sibling should be the only emitted case",
    );
}

/// Handwritten filtered binding must retain the later reordered block.
#[scenario(
    path = "tests/features/outline_blocks_filtered/later_block.feature",
    name = "Filtered stock delivery",
    tags = "@keep"
)]
fn filtered_stock_outline(
    #[from(stock_state)] stock_state: StockState,
    note: String,
    count: String,
    item: String,
) {
    let _ = stock_state;
    assert_eq!(
        (count.as_str(), item.as_str(), note.as_str()),
        ("3", "pears", "bulk order"),
        "filtering must retain the later block's values and header order",
    );
}

scenarios!(
    "tests/features/outline_blocks",
    fixtures = [stock_state: StockState],
);

scenarios!(
    "tests/features/outline_blocks_filtered",
    tags = "@keep",
    fixtures = [stock_state: StockState],
);

/// Assert the two stock cases exist for both macros under their exact names.
fn stock_case_names() -> (&'static str, &'static str) {
    (
        "stock_outline_from_examples::case_1_standard_ordering_apples",
        "stock_outline_from_examples::case_2_supplier_ordering_3",
    )
}

#[test]
fn stock_outline_emits_exactly_two_cases_in_both_macros() {
    let names = listed_tests();
    let (handwritten_first, handwritten_second) = stock_case_names();
    assert_exact_cases(
        &names,
        "stock_outline_from_examples",
        &[
            "case_1_standard_ordering_apples",
            "case_2_supplier_ordering_3",
        ],
    );
    assert_exact_cases(
        &names,
        "outline_blocks_scenarios::stock_receive_stock",
        &[
            "case_1_standard_ordering_apples",
            "case_2_supplier_ordering_3",
        ],
    );
    assert!(
        names.iter().any(|name| name == handwritten_first)
            && names.iter().any(|name| name == handwritten_second),
        "handwritten case names should be listed: {names:?}",
    );
}

#[test]
fn each_stock_case_runs_its_exact_pair_and_substitutions() {
    for (suffix, pair) in [
        ("case_1_standard_ordering_apples", "2 apples"),
        ("case_2_supplier_ordering_3", "3 pears"),
    ] {
        assert_case_passes(
            &format!("stock_outline_from_examples::{suffix}"),
            Some(pair),
        );
        assert_case_passes(
            &format!("outline_blocks_scenarios::stock_receive_stock::{suffix}"),
            Some(pair),
        );
    }
}

#[test]
fn empty_blocks_emit_only_populated_cases_in_both_macros() {
    let names = listed_tests();
    assert_exact_cases(&names, "empty_blocks_outline", &["case_1_populated_4"]);
    assert_exact_cases(
        &names,
        "outline_blocks_scenarios::empty_blocks_empty_siblings_are_ignored",
        &["case_1_populated_4"],
    );
    assert!(
        !names
            .iter()
            .any(|name| name.contains("only_empty_blocks_are_skipped")),
        "a zero-case outline must not produce a phantom bulk test: {names:?}",
    );
    assert_case_passes("empty_blocks_outline::case_1_populated_4", None);
    assert_case_passes(
        "outline_blocks_scenarios::empty_blocks_empty_siblings_are_ignored::case_1_populated_4",
        None,
    );
}

#[test]
fn filtered_later_block_emits_only_its_reordered_row() {
    let names = listed_tests();
    assert_exact_cases(&names, "filtered_stock_outline", &["case_1_later_kept_3"]);
    assert_exact_cases(
        &names,
        "outline_blocks_filtered_scenarios::later_block_filtered_stock_delivery",
        &["case_1_later_kept_3"],
    );
    assert!(
        !names.iter().any(|name| name.contains("earlier_dropped")),
        "the dropped earlier block must not produce a case: {names:?}",
    );
    assert_case_passes("filtered_stock_outline::case_1_later_kept_3", None);
    assert_case_passes(
        "outline_blocks_filtered_scenarios::later_block_filtered_stock_delivery::case_1_later_kept_3",
        None,
    );
}
