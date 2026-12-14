//! Compile-pass fixture for named plain step parameters.
//!
//! Each function declares its parameters in an order that differs from the
//! pattern. Macro expansion must accept the signature and select captures and
//! type hints by placeholder name.

use rstest_bdd_macros::given;

#[given("{a} then {b}")]
fn swapped_parameters(b: i32, a: i32) {
    let _ = (a, b);
}

#[given("the word {word:string} and {count:u32}")]
fn hinted_parameters(count: u32, word: &str) {
    let _ = (count, word);
}

#[given("from {first} to {second}")]
fn explicit_from_names(
    #[from(second)] second_alias: String,
    #[from(first)] first_alias: String,
) {
    let _ = (second_alias, first_alias);
}

fn main() {}
