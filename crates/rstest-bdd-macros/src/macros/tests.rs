//! Unit tests for step-attribute diagnostic help text and pattern selection.

use syn::parse_quote;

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

#[test]
fn explicit_literal_is_returned_verbatim_with_its_original_span() {
    let ident: syn::Ident = parse_quote!(user_logs_in);
    let literal: syn::LitStr = parse_quote!(" the user logs in ");

    let chosen = determine_step_pattern(Some(literal.clone()), &ident);

    assert_eq!(
        chosen.value(),
        " the user logs in ",
        "explicit text, including whitespace, must be preserved"
    );
    assert!(
        same_span(chosen.span(), literal.span()),
        "explicit literal must keep its source span"
    );
}

#[test]
fn explicit_empty_literal_stays_explicit() {
    let ident: syn::Ident = parse_quote!(user_logs_in);
    let literal: syn::LitStr = parse_quote!("");

    let chosen = determine_step_pattern(Some(literal.clone()), &ident);

    assert_eq!(chosen.value(), "", "the empty literal must not infer");
    assert!(
        same_span(chosen.span(), literal.span()),
        "explicit empty literal must keep its source span"
    );
}

#[test]
fn missing_and_whitespace_literals_infer_at_the_identifier_span() {
    let ident: syn::Ident = parse_quote!(r#type_logs_in);
    let whitespace: syn::LitStr = parse_quote!("   ");

    let missing = determine_step_pattern(None, &ident);
    let from_whitespace = determine_step_pattern(Some(whitespace), &ident);

    assert_eq!(missing.value(), "type logs in", "raw prefix is stripped");
    assert_eq!(
        from_whitespace.value(),
        "type logs in",
        "whitespace-only literal infers from a raw identifier"
    );
    assert!(
        same_span(missing.span(), ident.span()),
        "inferred value must carry the identifier's source span"
    );
    assert!(
        same_span(from_whitespace.span(), ident.span()),
        "inferred value must carry the identifier's source span"
    );
}
