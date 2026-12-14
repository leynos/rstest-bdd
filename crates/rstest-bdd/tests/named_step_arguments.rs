//! Behavioural tests for binding plain step parameters by placeholder name.
//!
//! Each step declares its parameters in an order that differs from the pattern,
//! so a positional binding would either swap the values or apply a `:string`
//! hint to the wrong parameter.

use rstest_bdd_macros::{given, scenario};

#[given("{a} then {b}")]
fn swapped_parameters(b: i32, a: i32) {
    assert_eq!(
        (a, b),
        (1, 2),
        "plain parameters must bind to the placeholders they name"
    );
}

#[given("from {first} to {second}")]
fn explicit_from_names(
    #[from(second)] second_alias: String,
    #[from(first)] first_alias: String,
) {
    assert_eq!(
        (first_alias.as_str(), second_alias.as_str()),
        ("Alice", "Bob"),
        "explicit #[from] names must select their placeholders"
    );
}

#[given("the word {word:string} and {count:u32}")]
fn hinted_parameters(count: u32, word: &str) {
    assert_eq!(
        word, "hello",
        "the :string hint must apply to the placeholder it annotates"
    );
    assert_eq!(
        count, 7,
        "the numeric parameter must receive its own placeholder"
    );
}

#[scenario(path = "tests/features/named_step_arguments.feature")]
fn parameters_bind_by_placeholder_name() {}

#[scenario(
    path = "tests/features/named_step_arguments.feature",
    name = "Explicit from names select placeholders"
)]
fn explicit_from_names_select_placeholders() {}

#[scenario(
    path = "tests/features/named_step_arguments.feature",
    name = "Type hints follow the placeholder they annotate"
)]
fn type_hints_follow_their_placeholder() {}
