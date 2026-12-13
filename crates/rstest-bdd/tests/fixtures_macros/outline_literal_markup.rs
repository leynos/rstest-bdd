//! Compile-pass fixture: angle-bracket text that names no Examples column is
//! literal. The outline compiles even though `<message>` and `<undeclared>`
//! are not declared, and only `<label>` is substituted.
use rstest_bdd_macros::{given, scenario};

#[given("the payload {payload} for {target}")]
fn payload(payload: String, target: String) {
    assert_eq!(
        payload, "<message>apples</message>",
        "only the declared column should be substituted"
    );
    assert_eq!(
        target, "<undeclared>",
        "an undeclared token should reach the step verbatim"
    );
}

#[scenario(path = "outline_literal_markup.feature")]
fn literal_markup(label: String) { let _ = label; }

// Compile-time guard: fail fast if the feature path changes.
const _: &str = include_str!("outline_literal_markup.feature");

fn main() {}
