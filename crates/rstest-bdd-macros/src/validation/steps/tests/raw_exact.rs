//! Validation regression for raw-exact text whose regex rejects that text.
//!
//! A definition such as `number {n:u32}` compiles to a regex that only accepts
//! digit arguments, yet the pattern's own literal text is also a valid step
//! string. Raw exact matching is the highest selection class, so strict
//! compile-time validation must accept that step text even though the regex
//! would reject it at execution time.

use serial_test::serial;

use super::{
    super::*,
    support::{clear_registry, create_test_step},
};

#[test]
#[serial]
fn strict_validation_accepts_raw_exact_text_whose_regex_rejects_it() {
    clear_registry();
    let pattern = syn::LitStr::new("number {n:u32}", proc_macro2::Span::call_site());
    register_step(StepKeyword::Given, &pattern);
    let steps = [create_test_step(StepKeyword::Given, "number {n:u32}")];

    assert!(
        validate_steps_exist(&steps, true).is_ok(),
        "strict validation must accept the raw-exact pattern text"
    );
    assert!(
        validate_steps_exist(&steps, false).is_ok(),
        "non-strict validation must accept the raw-exact pattern text"
    );
}
