//! Behavioural test for Examples values that look like placeholders.
//!
//! Placeholders are found in the original step content only, and each value
//! is inserted once and never rescanned, so a value such as `<second>` reaches
//! the step verbatim instead of being replaced by the `second` column's value.
//! Step text, docstrings, and data-table cells all follow that rule.

use std::cell::RefCell;

use rstest::fixture;
use rstest_bdd_macros::{scenario, when};

/// Records the substituted content each step receives, in step order.
#[derive(Default)]
struct ContentJournal {
    texts: RefCell<Vec<String>>,
    tables: RefCell<Vec<Vec<Vec<String>>>>,
}

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn journal() -> ContentJournal { ContentJournal::default() }

#[when("the step text holds {first:string} and {second:string}")]
fn step_text_holds(journal: &ContentJournal, first: String, second: String) {
    journal.texts.borrow_mut().push(format!("{first} {second}"));
}

#[when("the docstring holds:")]
fn docstring_holds(journal: &ContentJournal, docstring: String) {
    journal.texts.borrow_mut().push(docstring.trim().to_owned());
}

#[when("the table holds:")]
fn table_holds(journal: &ContentJournal, datatable: Vec<Vec<String>>) {
    journal.tables.borrow_mut().push(datatable);
}

#[scenario(path = "tests/features/outline_placeholder_values.feature")]
fn substituted_values_are_kept_verbatim(journal: ContentJournal, first: String, second: String) {
    let expected_text = format!("{first} {second}");
    let expected_table = vec![
        vec!["first".to_owned(), "second".to_owned()],
        vec![first, second],
    ];
    assert_eq!(
        journal.texts.into_inner(),
        [expected_text.clone(), expected_text],
        "the step and docstring should record the verbatim substituted values",
    );
    assert_eq!(
        journal.tables.into_inner(),
        [expected_table],
        "the table should record the verbatim substituted cells",
    );
}
