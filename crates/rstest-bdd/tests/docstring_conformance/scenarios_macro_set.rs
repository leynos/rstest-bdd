//! `scenarios!` entry-point conformance for attributed `DocString`s.

use std::cell::RefCell;

use rstest::fixture;
use rstest_bdd::DocString;
use rstest_bdd_macros::{given, scenarios, then};

use super::{Captured, record, set_owned};

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn journal() -> RefCell<Vec<Captured>> { RefCell::default() }

#[given("the scenarios-macro background docstring is recorded")]
fn record_set_background(#[docstring] document: DocString, journal: &RefCell<Vec<Captured>>) {
    record(&document, journal);
}

#[given("the scenarios-macro outline docstring is recorded")]
fn record_set_outline(#[docstring] document: DocString, journal: &RefCell<Vec<Captured>>) {
    record(&document, journal);
}

#[then("the scenarios-macro docstring carries annotation \"{annotation}\" and body \"{body}\"")]
fn assert_scenarios_macro_records(
    journal: &RefCell<Vec<Captured>>,
    annotation: String,
    body: String,
) {
    let recorded = journal.borrow();
    let [background, outline] = recorded.as_slice() else {
        panic!("expected the set background plus the outline step: {recorded:?}");
    };
    assert_eq!(
        *background,
        set_owned("\nset-background\n", "text/x-set-background", 5, 7),
        "each generated scenarios! case must record its background first",
    );
    assert_eq!(
        *outline,
        set_owned(&format!("\n{body}\n"), &annotation, 12, 7),
        "the outline record must match the selected row's annotation, body and template source",
    );
}

scenarios!(
    "tests/features/docstring_conformance_set",
    tags = "@conformance",
    fixtures = [journal: RefCell<Vec<Captured>>]
);
