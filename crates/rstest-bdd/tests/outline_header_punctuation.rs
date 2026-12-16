//! Behavioural test for Scenario Outline headers with spaces and punctuation.
//!
//! `scenarios!` sanitizes header names into Rust identifiers, so this path can
//! exercise headers that a `#[scenario]` function parameter cannot spell.

use rstest_bdd_macros::{scenarios, when};

#[when("the header values are {start} and {item}")]
fn header_values(start: String, item: String) {
    assert_eq!(
        start, "3",
        "a declared header containing a space should be substituted"
    );
    assert_eq!(
        item, "apples",
        "a declared header containing punctuation should be substituted"
    );
}

scenarios!("tests/features/outline_headers");
