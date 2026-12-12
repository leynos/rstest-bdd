//! Compile-time fixture pinning the Examples diagnostic precedence.
//!
//! The annotated docstring is unclosed, so the parser fails. Under the
//! `compile-time-validation` feature the line-based Examples check runs over
//! the original source first and reports the malformed table instead.
use rstest_bdd_macros::scenario;

#[scenario(path = "malformed_examples.feature")]
fn malformed_examples() {}

fn main() {}