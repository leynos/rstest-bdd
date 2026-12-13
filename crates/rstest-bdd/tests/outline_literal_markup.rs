//! Behavioural tests for literal angle-bracket text in scenario outlines.
//!
//! Only a token naming a declared Examples column is a placeholder. XML tags,
//! generic types and any other undeclared `<...>` text reach the step
//! unchanged, repeated placeholders are all substituted, and a substituted
//! value that looks like a placeholder is never substituted again. Step text,
//! docstrings and data-table cells follow the same rule, through both
//! `#[scenario]` and `scenarios!`.

use std::cell::RefCell;

use rstest::fixture;
use rstest_bdd_macros::{scenario, then, when};

/// Records the substituted content each step receives.
#[derive(Default)]
struct ContentJournal {
    /// The quoted text captured from the step-text step.
    text: RefCell<Option<String>>,
    /// The docstring attached to the docstring step.
    docstring: RefCell<Option<String>>,
    /// The data table attached to the table step.
    table: RefCell<Option<Vec<Vec<String>>>>,
}

/// The content one Examples row should deliver to the steps.
#[derive(Debug, PartialEq, Eq)]
struct Content {
    /// Step text with XML around a repeated placeholder.
    text: Option<String>,
    /// Docstring with XML, an attribute and a repeated placeholder.
    docstring: Option<String>,
    /// Table with literal markup cells beside substituted cells.
    table: Option<Vec<Vec<String>>>,
}

impl Content {
    /// Build the expected content from one Examples row.
    fn expected(label: &str, id: &str, second: &str) -> Self {
        let row = |cells: [&str; 2]| cells.iter().map(|&cell| cell.to_owned()).collect();
        Self {
            text: Some(format!("<note>{label} and {label}</note>")),
            docstring: Some(format!(
                "<message><item id=\"{id}\">{label}</item>{label}</message>"
            )),
            table: Some(vec![
                row(["tag", "value"]),
                row(["<item>", &format!("{label}/{label}")]),
                row(["Vec<T>", second]),
            ]),
        }
    }
}

impl ContentJournal {
    /// Snapshot the recorded content for comparison.
    fn content(&self) -> Content {
        Content {
            text: self.text.borrow().clone(),
            docstring: self.docstring.borrow().clone(),
            table: self.table.borrow().clone(),
        }
    }
}

/// Provide an empty journal for each generated outline case.
#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn journal() -> ContentJournal { ContentJournal::default() }

/// Strip the quotes a `{value:string}` capture keeps around its content.
fn unquote(value: &str) -> &str { value.trim_matches('"') }

/// Record the quoted step text.
#[when("the step text is {text:string}")]
fn step_text(journal: &ContentJournal, text: String) {
    journal.text.replace(Some(unquote(&text).to_owned()));
}

/// Record the docstring without its surrounding whitespace.
#[when("the docstring is:")]
fn docstring_is(journal: &ContentJournal, docstring: String) {
    journal.docstring.replace(Some(docstring.trim().to_owned()));
}

/// Record the data table.
#[when("the table is:")]
fn table_is(journal: &ContentJournal, datatable: Vec<Vec<String>>) {
    journal.table.replace(Some(datatable));
}

/// Check the recorded content against the Examples row named in the step.
#[then("the content was built from {label:string}, {id:string} and {second:string}")]
fn content_was_built_from(journal: &ContentJournal, label: String, id: String, second: String) {
    assert_eq!(
        journal.content(),
        Content::expected(unquote(&label), unquote(&id), unquote(&second)),
        "steps should receive declared values once and undeclared markup verbatim"
    );
}

/// Each Examples row substitutes its declared columns and nothing else.
#[scenario(path = "tests/features/outline_literal_markup/outline_literal_markup.feature")]
fn only_declared_columns_are_substituted(
    journal: ContentJournal,
    label: String,
    id: String,
    second: String,
) {
    assert!(
        matches!(
            (label.as_str(), id.as_str(), second.as_str()),
            ("apples", "7", "<label>") | ("pears", "9", "<id>")
        ),
        "unexpected Examples row {label}/{id}/{second}"
    );
    assert_eq!(
        journal.content(),
        Content::expected(&label, &id, &second),
        "the scenario should observe the same content as its steps"
    );
}

mod via_scenarios_macro {
    //! The same outline expanded by `scenarios!`, whose steps assert the content.

    use rstest_bdd_macros::scenarios;

    use super::{ContentJournal, journal};

    scenarios!(
        "tests/features/outline_literal_markup",
        fixtures = [journal: ContentJournal]
    );
}
