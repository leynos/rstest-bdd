//! Table tests for callable scenario validation.

use rstest::rstest;
use syn::parse_quote;

use super::{reject_outline, validate_attributes, validate_callable, validate_signature};
use crate::macros::scenario::args::{AttributeSelection, ScenarioArgs};

/// Parse a function signature for one validation case.
fn signature(source: &str) -> syn::Result<syn::Signature> {
    syn::parse_str::<syn::ItemFn>(source).map(|item| item.sig)
}

/// Parse function attributes for one validation case.
fn attributes(source: &str) -> syn::Result<Vec<syn::Attribute>> {
    syn::parse_str::<syn::ItemFn>(source).map(|item| item.attrs)
}

#[test]
fn accepts_a_synchronous_parameterless_signature() -> syn::Result<()> {
    validate_signature(&signature("fn example() {}")?)
}

#[rstest]
#[case("async fn example() {}", "async")]
#[case("fn example(value: u32) {}", "parameters")]
#[case("fn example(rstest_bdd_harness_context: u32) {}", "parameters")]
fn rejects_signatures_that_cannot_be_called_directly(
    #[case] source: &str,
    #[case] expected: &str,
) -> syn::Result<()> {
    let error = validate_signature(&signature(source)?)
        .expect_err("the signature must be rejected in callable mode");
    assert!(
        error.to_string().contains(expected),
        "the diagnostic must mention `{expected}`: {error}"
    );
    Ok(())
}

#[test]
fn accepts_ordinary_source_attributes() -> syn::Result<()> {
    let attrs =
        attributes("#[cfg(feature = \"example\")]\n#[doc = \"An example.\"]\nfn example() {}")?;
    validate_attributes(&attrs)
}

#[rstest]
#[case("#[test]\nfn example() {}")]
#[case("#[tokio::test]\nfn example() {}")]
#[case("#[gpui::test]\nfn example() {}")]
#[case("#[rstest]\nfn example() {}")]
#[case("#[rstest::rstest]\nfn example() {}")]
#[case("#[test_attr(tokio::test)]\nfn example() {}")]
#[case("#[test_case(1)]\nfn example() {}")]
#[case("#[case(1)]\nfn example() {}")]
#[case("#[should_panic]\nfn example() {}")]
#[case("#[ignore]\nfn example() {}")]
fn rejects_test_wrapper_attributes(#[case] source: &str) -> syn::Result<()> {
    let attrs = attributes(source)?;
    let error = validate_attributes(&attrs)
        .expect_err("a test-wrapper attribute must be rejected in callable mode");
    assert!(
        error.to_string().contains("turns it into a test"),
        "the diagnostic must explain the conflict: {error}"
    );
    Ok(())
}

#[test]
fn rejects_a_selected_outline() {
    let selection = AttributeSelection::Callable {
        span: proc_macro2::Span::call_site(),
    };
    let error =
        reject_outline(&selection, true).expect_err("an outline must be rejected in callable mode");
    assert!(
        error.to_string().contains("scenario outline"),
        "the diagnostic must name the outline restriction: {error}"
    );
}

#[test]
fn accepts_a_row_free_scenario() {
    let selection = AttributeSelection::Callable {
        span: proc_macro2::Span::call_site(),
    };
    reject_outline(&selection, false).expect("a row-free scenario must be callable");
}

#[test]
fn an_omitted_attribute_selection_keeps_ordinary_outlines() {
    let policy: syn::Path = parse_quote!(rstest_bdd_harness::DefaultAttributePolicy);
    reject_outline(&AttributeSelection::Omitted, true)
        .expect("omission must preserve ordinary outline emission");
    reject_outline(&AttributeSelection::Policy(policy), true)
        .expect("an explicit policy must preserve ordinary outline emission");
}

/// Parse scenario arguments for a callable-gate case.
fn scenario_args(source: proc_macro2::TokenStream) -> ScenarioArgs {
    syn::parse2(source).expect("scenario arguments should parse")
}

/// Parse an annotated function for a callable-gate case.
fn item(source: &str) -> syn::ItemFn {
    syn::parse_str(source).expect("the annotated function should parse")
}

#[test]
fn validate_callable_accepts_async_and_parameterized_functions_without_the_opt_in() {
    let async_item = item("async fn example() {}");
    let parameterized = item("fn example(value: u32) {}");
    for parsing in [
        scenario_args(quote::quote!(path = "test.feature")),
        scenario_args(quote::quote!(
            path = "test.feature",
            attributes = rstest_bdd_harness::DefaultAttributePolicy
        )),
    ] {
        validate_callable(&parsing, &async_item)
            .expect("ordinary emission must accept an async signature");
        validate_callable(&parsing, &parameterized)
            .expect("ordinary emission must accept parameters");
    }
}

#[rstest]
#[case("async fn example() {}", "async")]
#[case("fn example(value: u32) {}", "parameters")]
#[case("fn example(#[from(world)] world: World) {}", "parameters")]
#[case("#[rstest]\nfn example() {}", "turns it into a test")]
#[case("#[tokio::test]\nasync fn example() {}", "async")]
#[case("#[should_panic]\nfn example() {}", "turns it into a test")]
fn validate_callable_rejects_unsupported_items_with_the_opt_in(
    #[case] source: &str,
    #[case] expected: &str,
) {
    let parsing = scenario_args(quote::quote!(path = "test.feature", attributes = []));
    let error = validate_callable(&parsing, &item(source))
        .expect_err("callable emission must reject the unsupported construct");
    assert!(
        error.to_string().contains(expected),
        "the diagnostic must mention `{expected}`: {error}"
    );
}
