//! Unit tests for step-attribute diagnostic help text and pattern selection.

use super::{determine_step_pattern, signature_error_help};
use crate::{StepKeyword, codegen::wrapper::args::classify::DUPLICATE_DATATABLE_ERROR};

#[test]
fn duplicate_datatable_help_names_the_remedy() {
    // Pins the `DUPLICATE_DATATABLE_ERROR` -> help-text mapping directly,
    // independent of the trybuild fixture (which only runs under `cargo test`,
    // not `make test`/nextest).
    let help = signature_error_help(DUPLICATE_DATATABLE_ERROR, StepKeyword::Given);
    assert_eq!(help, "Remove one of the DataTable parameters.");
}

/// Whether two spans refer to the same source range.
fn same_span(left: proc_macro2::Span, right: proc_macro2::Span) -> bool {
    left.start() == right.start() && left.end() == right.end()
}

/// Parse one attribute and its function from one source string.
///
/// The attribute literal and the function identifier therefore carry distinct
/// real source positions, so a span comparison cannot pass merely because both
/// tokens inherited one call-site span.
fn parse_attribute_and_item(source: &str) -> (syn::Attribute, syn::ItemFn) {
    let file: syn::File = syn::parse_str(source).expect("test source should parse");
    let mut items = file.items.into_iter();
    let Some(syn::Item::Fn(item)) = items.next() else {
        panic!("test source must contain one function");
    };
    let Some(attr) = item
        .attrs
        .iter()
        .find(|attr| {
            attr.path().is_ident("given")
                || attr.path().is_ident("when")
                || attr.path().is_ident("then")
        })
        .cloned()
    else {
        panic!("test function must carry a step attribute");
    };
    (attr, item)
}

/// Extract the pattern literal from a step attribute's argument list.
fn attribute_literal(attr: &syn::Attribute) -> syn::LitStr {
    match &attr.meta {
        syn::Meta::List(list) => syn::parse2::<syn::LitStr>(list.tokens.clone())
            .expect("step attribute should carry a string literal"),
        other => panic!("step attribute should take literal arguments: {other:?}"),
    }
}

/// Assert that `determine_step_pattern` chooses `expected` at the right span.
///
/// `literal` is the attribute's text when it carries one; `None` selects a
/// bare attribute with no literal. The literal and identifier spans are checked
/// to differ before the chosen span is compared, so a call-site span cannot
/// pass the test by accident.
fn assert_pattern_choice(source: &str, literal: Option<&str>, expected: &str, explicit: bool) {
    let (attr, item) = parse_attribute_and_item(source);
    let ident = item.sig.ident;
    let parsed_literal = literal.map(|_| attribute_literal(&attr));
    if let Some(parsed) = &parsed_literal {
        assert!(
            !same_span(parsed.span(), ident.span()),
            "the parsed literal and identifier must have distinct source spans"
        );
        assert_eq!(
            parsed.value(),
            literal.unwrap_or_default(),
            "the parsed literal should carry the attribute text"
        );
    }
    let chosen = determine_step_pattern(parsed_literal.clone(), &ident);
    assert_eq!(
        chosen.value(),
        expected,
        "determine_step_pattern should choose the decision-table spelling"
    );
    let expected_span = if explicit {
        parsed_literal
            .as_ref()
            .map_or_else(|| ident.span(), syn::LitStr::span)
    } else {
        ident.span()
    };
    assert!(
        same_span(chosen.span(), expected_span),
        "chosen pattern should keep the {} span; source={source:?}",
        if explicit { "literal" } else { "identifier" }
    );
}

#[test]
fn explicit_literal_is_returned_verbatim_with_its_original_span() {
    assert_pattern_choice(
        r#"#[given(" the user logs in ")] fn user_logs_in() {}"#,
        Some(" the user logs in "),
        " the user logs in ",
        true,
    );
}

#[test]
fn explicit_empty_literal_stays_explicit() {
    assert_pattern_choice(r#"#[given("")] fn user_logs_in() {}"#, Some(""), "", true);
}

#[test]
fn missing_and_whitespace_literals_infer_at_the_identifier_span() {
    assert_pattern_choice(
        "#[given] fn r#type_logs_in() {}",
        None,
        "type logs in",
        false,
    );
    assert_pattern_choice(
        r#"#[given("   ")] fn r#type_logs_in() {}"#,
        Some("   "),
        "type logs in",
        false,
    );
}
