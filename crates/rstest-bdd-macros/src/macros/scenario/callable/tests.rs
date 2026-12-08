//! Table tests for callable scenario validation.

use rstest::rstest;
use syn::parse_quote;

use super::{reject_outline, validate_attributes, validate_signature};
use crate::macros::scenario::args::AttributeSelection;

/// Parse a function signature for one validation case.
fn signature(source: &str) -> syn::Signature {
    let item: syn::ItemFn = syn::parse_str(source).expect("test source must be a function");
    item.sig
}

/// Parse function attributes for one validation case.
fn attributes(source: &str) -> Vec<syn::Attribute> {
    let item: syn::ItemFn = syn::parse_str(source).expect("test source must be a function");
    item.attrs
}

#[test]
fn accepts_a_synchronous_parameterless_signature() {
    validate_signature(&signature("fn example() {}"))
        .expect("a plain synchronous function must be callable");
}

#[rstest]
#[case("async fn example() {}", "async")]
#[case("fn example(value: u32) {}", "parameters")]
#[case("fn example(rstest_bdd_harness_context: u32) {}", "parameters")]
fn rejects_signatures_that_cannot_be_called_directly(#[case] source: &str, #[case] expected: &str) {
    let error = validate_signature(&signature(source))
        .expect_err("the signature must be rejected in callable mode");
    assert!(
        error.to_string().contains(expected),
        "the diagnostic must mention `{expected}`: {error}"
    );
}

#[test]
fn accepts_ordinary_source_attributes() {
    let attrs =
        attributes("#[cfg(feature = \"example\")]\n#[doc = \"An example.\"]\nfn example() {}");
    validate_attributes(&attrs).expect("cfg and doc must be preserved");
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
fn rejects_test_wrapper_attributes(#[case] source: &str) {
    let attrs = attributes(source);
    let error = validate_attributes(&attrs)
        .expect_err("a test-wrapper attribute must be rejected in callable mode");
    assert!(
        error.to_string().contains("turns it into a test"),
        "the diagnostic must explain the conflict: {error}"
    );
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
