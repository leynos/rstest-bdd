//! Compile-time fixture validating punctuated tag filters expand.
//!
//! A `tags = "..."` filter naming a tag that contains a colon or a full stop
//! must parse, where `v0.7.0` rejected the character. Successful compilation of
//! `@stage:draft` and `@v1.2` proves the lexer accepts the characters end to
//! end. Runtime selection is asserted by the behavioural test
//! `tests/punctuated_tags.rs`; this fixture only observes that it compiles.
use rstest_bdd_macros::{given, scenario};

#[given("a punctuated tag fixture step")]
fn punctuated_tag_fixture_step() {}

#[scenario(path = "scenario_punctuated_tags.feature", tags = "@stage:draft")]
fn punctuated_tag_filter_with_colon() {}

#[scenario(
    path = "scenario_punctuated_tags.feature",
    name = "Versioned scenario",
    tags = "@v1.2"
)]
fn punctuated_tag_filter_with_full_stop() {}

// Compile-time guard: fail fast if the feature path changes.
const _: &str = include_str!("scenario_punctuated_tags.feature");

fn main() {}
