//! Generated-wrapper snapshots for typed harness-context extractors (O8).
//!
//! The snapshots pin the emitted shape for a shared extractor, an exclusive
//! extractor beside a mutable world fixture, two wildcard extractors, the
//! marker spelling, and an asynchronous step. A token-level companion test
//! checks that the extractor's guard acquisition is the marker's, differing
//! only in the error type that reports the written view (D19).

use std::collections::HashSet;

use proc_macro2::TokenStream;
use quote::ToTokens;
use rstest::rstest;
use serial_test::serial;
use syn::parse_quote;

use super::{
    WrapperConfig,
    args::{ExtractedArgs, FixtureArg, classify::harness_extractor::ParamLabel, extract_args},
    emit::{effective_fixture_type, reset_wrapper_counter_for_tests},
    generate_wrapper_code,
};
use crate::{StepKeyword, return_classifier::StepReturnStrategy};

/// Build a wrapper for one step source.
fn wrapper_for_step(src: &str, is_async_step: bool) -> TokenStream {
    let mut func: syn::ItemFn = match syn::parse_str(src) {
        Ok(func) => func,
        Err(error) => panic!("fixture step must parse: {error}"),
    };
    let mut placeholders = HashSet::new();
    let args: ExtractedArgs = match extract_args(&mut func, &mut placeholders) {
        Ok(args) => args,
        Err(error) => panic!("fixture step must classify: {error}"),
    };
    let config = WrapperConfig {
        ident: &func.sig.ident,
        is_async_step,
        args: &args,
        pattern: &parse_quote!("an extractor step"),
        keyword: StepKeyword::When,
        placeholder_names: &[],
        placeholder_hints: &[],
        capture_count: 0,
        strategy: StepReturnStrategy::Unit,
    };
    generate_wrapper_code(&config)
}

/// Render a step source with a deterministic wrapper counter.
fn render(src: &str, is_async_step: bool) -> String {
    reset_wrapper_counter_for_tests();
    wrapper_for_step(src, is_async_step)
        .to_token_stream()
        .to_string()
}

#[test]
#[serial]
fn sync_shared_extractor_wrapper_snapshot() {
    let rendered = render("fn record(cx: Harness<Ctx>) {}", false);

    insta::assert_snapshot!(rendered);
}

#[test]
#[serial]
fn sync_exclusive_extractor_with_world_wrapper_snapshot() {
    let rendered = render(
        "fn act(mut cx: HarnessMut<Ctx>, world: &mut World) {}",
        false,
    );

    insta::assert_snapshot!(rendered);
}

#[test]
#[serial]
fn sync_two_wildcard_extractors_wrapper_snapshot() {
    let rendered = render("fn pair(_: Harness<Ctx>, _: Harness<Ctx>) {}", false);

    insta::assert_snapshot!(rendered);
}

#[test]
#[serial]
fn sync_marker_wrapper_snapshot() {
    let rendered = render("fn record(#[harness_context] ctx: &Ctx) {}", false);

    insta::assert_snapshot!(rendered);
}

#[test]
#[serial]
fn async_shared_extractor_wrapper_snapshot() {
    let rendered = render("async fn record(cx: Harness<Ctx>) {}", true);

    insta::assert_snapshot!(rendered);
}

#[test]
#[serial]
fn extractor_guard_matches_the_marker_except_for_the_error_type() {
    let extractor = render("fn record(cx: Harness<Ctx>) {}", false);
    let marker = render("fn record(#[harness_context] ctx: &Ctx) {}", false);

    for needle in ["borrow_ref", "FixtureRef", "& 'static Ctx", "value"] {
        assert!(
            extractor.contains(needle) && marker.contains(needle),
            "both spellings should contain {needle:?}:\nextractor: {extractor}\nmarker: {marker}"
        );
    }
    let compact = |text: &str| -> String {
        text.chars()
            .filter(|character| !character.is_whitespace())
            .collect()
    };
    let extractor_compact = compact(&extractor);
    let marker_compact = compact(&marker);
    assert!(
        extractor_compact.contains("Harness<'_,"),
        "the extractor's error type names the written view: {extractor}"
    );
    assert!(
        !marker_compact.contains("Harness<'_"),
        "the marker's error type stays the inner type: {marker}"
    );
    assert!(
        extractor.contains("HarnessView"),
        "the extractor constructs its view through the sealed trait: {extractor}"
    );
}

#[rstest]
#[case::parenthesized(true)]
#[case::macro_forwarded(false)]
fn effective_fixture_type_reports_full_reference_for_grouped_unsized_referent(
    #[case] use_paren: bool,
) {
    let referent: syn::Type = parse_quote!(str);
    let wrapped_referent = if use_paren {
        syn::Type::Paren(syn::TypeParen {
            attrs: Vec::new(),
            paren_token: syn::token::Paren::default(),
            elem: Box::new(referent),
        })
    } else {
        syn::Type::Group(syn::TypeGroup {
            attrs: Vec::new(),
            group_token: syn::token::Group::default(),
            elem: Box::new(referent),
        })
    };
    let ty = syn::Type::Reference(syn::TypeReference {
        attrs: Vec::new(),
        and_token: syn::token::And::default(),
        lifetime: Some(parse_quote!('static)),
        mutability: None,
        elem: Box::new(wrapped_referent),
    });
    let pat = ParamLabel::Named(parse_quote!(text));
    let name: syn::Ident = parse_quote!(text);
    let fixture = FixtureArg {
        pat: &pat,
        name: &name,
        ty: &ty,
        harness: None,
    };

    let effective = effective_fixture_type(fixture);

    assert!(
        matches!(effective, syn::Type::Reference(_)),
        "a grouped unsized referent should report its full reference type, got {}",
        quote::quote!(#effective)
    );
}
