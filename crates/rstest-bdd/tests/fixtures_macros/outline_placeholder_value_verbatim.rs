//! Compile-pass fixture: an Examples value that looks like another column's
//! placeholder reaches the step verbatim instead of being substituted again.
use rstest_bdd_macros::{scenario, when};

#[when("the value is {value}")]
fn value(value: &str) {
    assert_eq!(
        value, "<second>",
        "the substituted value should reach the step verbatim"
    );
}

#[scenario(path = "outline_placeholder_value_verbatim.feature")]
fn placeholder_value_verbatim(first: String, second: String) {
    let _ = (first, second);
}

// Compile-time guard: fail fast if the feature path changes.
const _: &str = include_str!("outline_placeholder_value_verbatim.feature");

fn main() {}