//! Step definitions whose macro expansion and language-server index are
//! compared by the differential pairing test.
//!
//! The file is indexed by `syn` through the server indexer. Its
//! `#[given]`, `#[when]`, and `#[then]` attributes expand through the real
//! macro inside `crates/rstest-bdd/tests/step_pattern_pairing.rs`, which
//! includes the same definitions with `#[path]`. The two copies are compared by
//! `crates/rstest-bdd-server/tests/step_pattern_pairing.rs`.

use rstest_bdd_macros::{StepArgs, given, then, when};

#[given]
fn user_logs_in() {}

#[when]
fn r#type_logs_in() {}

#[when("")]
fn explicit_empty_literal_is_respected() {}

#[then(" ")]
fn whitespace_only_attribute_is_inferred() {}

#[then("explicit text is kept ")]
fn explicit_text_is_kept(_unused: u8) {}

#[given]
fn _leading_underscore() {}

#[when]
fn trailing_underscore_() {}

#[then]
fn r#match() {}

#[then("the count is {count:u32} and {count:u32}")]
fn repeated_placeholder(count: u32) {
    assert_eq!(count, 7, "both occurrences carry the same value");
}

#[given("explicit {count} binding")]
fn explicit_from_binding(#[from(count)] amount: u32) {
    assert_eq!(amount, 5, "explicit binding receives the placeholder value");
}

#[given("the {colour} apple")]
#[expect(
    clippy::used_underscore_binding,
    reason = "the assertion reads the underscore-prefixed binding the fixture exists to test"
)]
fn underscore_parameter(_colour: String) {
    assert_eq!(
        _colour.as_str(),
        "red",
        "one leading underscore compares equal to `colour`"
    );
}

#[given("the {_shape} pear")]
fn double_underscore_parameter(__shape: String) {
    assert_eq!(
        __shape, "green",
        "two leading underscores compare equal to `_shape`"
    );
}

#[when("with {count:u32} and {colour}")]
fn bundle_parameter(#[step_args] args: BundleArgs) {
    assert_eq!(args.count, 2, "bundle reads count");
    assert_eq!(args.colour, "red", "bundle reads colour");
}

/// `#[step_args]` bundle for the pairing fixture.
#[derive(Debug, StepArgs)]
struct BundleArgs {
    count: u32,
    colour: String,
}

#[given("the docstring step:")]
fn docstring_step(docstring: String) {
    assert_eq!(docstring.trim(), "a note", "docstring is passed through");
}

#[given("the table step:")]
fn table_step(datatable: Vec<Vec<String>>) {
    assert_eq!(
        datatable,
        vec![vec!["one".to_owned()]],
        "table rows are passed through"
    );
}
