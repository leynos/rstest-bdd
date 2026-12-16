//! Behavioural coverage for filters that name tags with punctuation.

use std::cell::RefCell;

use rstest::fixture;
use rstest_bdd_macros::{scenario, when};

/// Record the steps run by this generated case.
#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn labels() -> RefCell<Vec<String>> { RefCell::default() }

/// Capture the substituted label independently of the case argument.
#[when("the scenario labelled {label} runs")]
fn record_label(labels: &RefCell<Vec<String>>, label: String) { labels.borrow_mut().push(label); }

#[scenario(path = "tests/features/punctuated_tags.feature", tags = "@stage:draft")]
fn colon_tag_selects_its_scenario(labels: RefCell<Vec<String>>) {
    assert_eq!(labels.into_inner(), ["draft"]);
}

#[scenario(
    path = "tests/features/punctuated_tags.feature",
    name = "Versioned examples",
    tags = "@v1.2"
)]
fn full_stop_tag_selects_its_examples(labels: RefCell<Vec<String>>, label: String) {
    assert_eq!(label, "v1.2");
    assert_eq!(labels.into_inner(), [label]);
}
