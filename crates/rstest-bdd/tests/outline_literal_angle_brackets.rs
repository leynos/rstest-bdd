//! Behavioural test for literal angle-bracket text in Scenario Outlines.
//!
//! Only `<column>` tokens that exactly name a declared Examples header are
//! substituted. XML tags and other angle-bracket text in step text and
//! `DocStrings` must reach the step unchanged.

use std::cell::RefCell;

use rstest::fixture;
use rstest_bdd_macros::{scenario, when};

/// Records the exact payloads each step receives, in step order.
#[derive(Default)]
struct PayloadJournal {
    /// Payloads captured by the scenario's steps.
    received: RefCell<Vec<String>>,
}

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn journal() -> PayloadJournal { PayloadJournal::default() }

#[when("I send {label} items as {payload}")]
fn send_payload(journal: &PayloadJournal, label: String, payload: String) {
    journal
        .received
        .borrow_mut()
        .push(format!("{label}|{payload}"));
}

#[when("the payload template is:")]
fn payload_template(journal: &PayloadJournal, docstring: String) {
    journal
        .received
        .borrow_mut()
        .push(docstring.trim().to_owned());
}

#[scenario(path = "tests/features/outline_literal_angle_brackets.feature")]
fn literal_angle_brackets_survive(journal: PayloadJournal, label: &'static str) {
    let expected_payload = format!("<message><item>{label}</item></message>");
    let expected = [format!("{label}|{expected_payload}"), expected_payload];

    assert_eq!(
        journal.received.into_inner(),
        expected,
        "literal XML should survive with only declared references substituted"
    );
}
