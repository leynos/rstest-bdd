//! Registry-state and scoped-hint regressions for step validation.
//!
//! These cases pin decisions that are invisible through successful
//! validation: an empty local registry skips non-strict validation, scoped
//! hints list only matching definitions from unselected libraries with the
//! same keyword, and diagnostics render span coordinates faithfully.

use serial_test::serial;

use super::{
    super::{registration::format_location, *},
    support::{clear_registry, create_test_step},
};

/// Parse a string literal from source so its span carries coordinates.
fn parsed_pattern_literal(source: &str) -> syn::LitStr {
    match syn::parse_str::<syn::LitStr>(source) {
        Ok(literal) => literal,
        Err(error) => panic!("pattern literal should parse: {error}"),
    }
}

#[test]
fn formats_span_coordinates_and_omits_unset_locations() {
    assert_eq!(
        format_location(0, 0),
        "",
        "an unset line and column pair must render no location"
    );
    assert_eq!(
        format_location(2, 5),
        "line 2, column 5",
        "a source coordinate pair must render its line and column"
    );
}

#[test]
fn empty_registry_skips_non_strict_validation() {
    let defs = CrateDefs::default();
    assert_eq!(
        validate_registry_state(Some(&defs), "crate", false),
        RegistryDecision::Skip,
        "an empty local registry must skip non-strict validation"
    );
    assert_eq!(
        validate_registry_state(Some(&defs), "crate", true),
        RegistryDecision::Continue,
        "strict validation must continue against an empty local registry"
    );
}

#[test]
#[serial]
fn scoped_hints_ignore_unselected_definitions_with_other_keywords() {
    clear_registry();
    let account = syn::LitStr::new("an account step", proc_macro2::Span::call_site());
    let filesystem = syn::LitStr::new("the domain is empty", proc_macro2::Span::call_site());
    let payments = syn::LitStr::new("the domain is empty", proc_macro2::Span::call_site());
    register_step_in_library(StepKeyword::Given, &account, "accounts");
    register_step_in_library(StepKeyword::Given, &filesystem, "filesystem");
    register_step_in_library(StepKeyword::When, &payments, "payments");
    let steps = [create_test_step(StepKeyword::Given, "the domain is empty")];
    let libraries = vec![Box::<str>::from("accounts")];
    let Err(error) = validate_steps_exist_in_scope(&steps, &libraries, true) else {
        panic!("scoped validation must report the missing definition");
    };
    let message = error.to_string();
    assert!(
        message.contains("filesystem: 'the domain is empty'"),
        "matching unselected definition must be hinted: {message}"
    );
    assert!(
        !message.contains("payments"),
        "definitions for another keyword must not be hinted: {message}"
    );
}

#[test]
#[serial]
fn scoped_hints_ignore_unselected_definitions_that_do_not_match() {
    clear_registry();
    let account = syn::LitStr::new("an account step", proc_macro2::Span::call_site());
    let filesystem = syn::LitStr::new("a different account step", proc_macro2::Span::call_site());
    register_step_in_library(StepKeyword::Given, &account, "accounts");
    register_step_in_library(StepKeyword::Given, &filesystem, "filesystem");
    let steps = [create_test_step(StepKeyword::Given, "the domain is empty")];
    let libraries = vec![Box::<str>::from("accounts")];
    let Err(error) = validate_steps_exist_in_scope(&steps, &libraries, true) else {
        panic!("scoped validation must report the missing definition");
    };
    let message = error.to_string();
    assert!(
        message.contains("No matching step definition found"),
        "missing step must be reported: {message}"
    );
    assert!(
        !message.contains("unselected libraries"),
        "non-matching unselected definitions must not be hinted: {message}"
    );
}

#[test]
#[serial]
fn scoped_diagnostics_render_parsed_source_locations() {
    clear_registry();
    let accounts = parsed_pattern_literal("\n  \"the domain is empty\"");
    let filesystem = parsed_pattern_literal("\n  \"the domain is empty\"");
    register_step_in_library(StepKeyword::Given, &accounts, "accounts");
    register_step_in_library(StepKeyword::Given, &filesystem, "filesystem");
    let steps = [create_test_step(StepKeyword::Given, "the domain is empty")];
    let libraries = vec![Box::<str>::from("accounts"), Box::<str>::from("filesystem")];
    let Err(error) = validate_steps_exist_in_scope(&steps, &libraries, true) else {
        panic!("equal candidates must report ambiguity");
    };
    let message = error.to_string();
    assert!(
        message.contains("  - accounts: 'the domain is empty' (line 2, column 2)"),
        "ambiguity entry must render the parsed span location: {message}"
    );
    assert!(
        message.contains("  - filesystem: 'the domain is empty' (line 2, column 2)"),
        "ambiguity entry must render the parsed span location: {message}"
    );
}
