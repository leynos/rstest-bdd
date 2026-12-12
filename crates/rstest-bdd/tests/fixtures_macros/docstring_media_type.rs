//! Compile-time fixture validating media-type annotated docstrings expand.
//!
//! The scenario parses one feature containing bare, `"""json` and
//! `"""application/json; charset=utf-8` docstrings, so a successful compile
//! proves the annotated forms do not break macro expansion. Runtime
//! equivalence with the bare form is asserted by the behavioural test
//! `tests/docstring_media_type.rs`; this fixture does not observe the value.
use rstest_bdd_macros::{given, scenario};

#[given("a docstring is journalled")]
fn docstring_is_journalled(docstring: String) {
    let _ = docstring;
}

// Resolve the feature relative to this fixture to avoid brittle paths.
#[scenario(path = "docstring_media_type.feature")]
fn docstring_media_type() {}

// Compile-time guard: fail fast if the feature path changes.
const _: &str = include_str!("docstring_media_type.feature");

fn main() {}