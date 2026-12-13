//! Behavioural tests for data tables inside scenario outlines.
//!
//! Outline steps for every Examples row are emitted into a `const` table, so
//! the generated data-table literals must be valid in a constant context. A
//! Background table folds into each outline row too, so both are covered, and
//! the same feature runs through `#[scenario]` and `scenarios!`.

use std::cell::RefCell;

use rstest::fixture;
use rstest_bdd_macros::{given, scenario, then, when};

/// Records each data table a step receives, in step order.
#[derive(Default)]
struct TableJournal {
    /// Tables recorded in step order.
    tables: RefCell<Vec<Vec<Vec<String>>>>,
}

/// Provide an empty journal for each generated outline case.
#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn journal() -> TableJournal { TableJournal::default() }

/// Record the table attached to the Background step.
#[given("the background table:")]
fn background_table(journal: &TableJournal, datatable: Vec<Vec<String>>) {
    journal.tables.borrow_mut().push(datatable);
}

/// Record the table attached to the outline step.
#[when("the outline table is:")]
fn outline_table(journal: &TableJournal, datatable: Vec<Vec<String>>) {
    journal.tables.borrow_mut().push(datatable);
}

/// Check the recorded tables against the Examples row named in the step text.
#[then("the journal holds the background rows and {item} with {count}")]
fn journal_holds_rows(journal: &TableJournal, item: String, count: String) {
    assert_eq!(
        *journal.tables.borrow(),
        expected_tables(&item, &count),
        "recorded tables did not match the Examples row {item}/{count}"
    );
}

/// Convert a borrowed row into the owned cells a step receives.
fn row(cells: &[&str]) -> Vec<String> { cells.iter().map(|&cell| cell.to_owned()).collect() }

/// Build the Background table followed by the substituted outline table.
fn expected_tables(item: &str, count: &str) -> Vec<Vec<Vec<String>>> {
    vec![
        vec![row(&["key", "value"]), row(&["shelf", "north"])],
        vec![row(&["item", "count"]), row(&[item, count])],
    ]
}

/// Each Examples row receives the Background table and its substituted table.
#[scenario(path = "tests/features/outline_datatable/outline_datatable.feature")]
fn outline_tables_are_substituted(journal: TableJournal, item: String, count: String) {
    assert!(
        matches!(
            (item.as_str(), count.as_str()),
            ("apples", "3") | ("pears", "7")
        ),
        "unexpected Examples row {item}/{count}"
    );
    assert_eq!(
        journal.tables.into_inner(),
        expected_tables(&item, &count),
        "recorded tables did not match the expected rows"
    );
}

mod via_scenarios_macro {
    //! The same outline expanded by `scenarios!`, whose steps assert the rows.

    use rstest_bdd_macros::scenarios;

    use super::{TableJournal, journal};

    scenarios!(
        "tests/features/outline_datatable",
        fixtures = [journal: TableJournal]
    );
}
