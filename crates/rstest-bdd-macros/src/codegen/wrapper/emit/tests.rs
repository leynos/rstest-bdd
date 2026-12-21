//! Tests for wrapper code generation helpers.

use rstest::rstest;
use syn::{parse_quote, parse_str};

use super::{
    FixtureArg,
    effective_fixture_type,
    identifiers::{WrapperIdents, generate_wrapper_identifiers},
};
use crate::{
    codegen::wrapper::args::classify::harness_extractor::ParamLabel,
    utils::ident::sanitize_ident,
};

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

/// Identifiers `generate_wrapper_identifiers` is expected to derive.
#[derive(Clone, Copy)]
struct ExpectedIdents {
    wrapper: &'static str,
    async_wrapper: &'static str,
    constant: &'static str,
    pattern: &'static str,
}

#[rstest]
#[case(
    "préférence",
    3,
    ExpectedIdents {
        wrapper: "__rstest_bdd_wrapper_pr_f_rence_3",
        async_wrapper: "__rstest_bdd_async_wrapper_pr_f_rence_3",
        constant: "__RSTEST_BDD_FIXTURES_PR_F_RENCE_3",
        pattern: "__RSTEST_BDD_PATTERN_PR_F_RENCE_3",
    }
)]
#[case(
    "数字",
    2,
    ExpectedIdents {
        wrapper: "__rstest_bdd_wrapper___2",
        async_wrapper: "__rstest_bdd_async_wrapper___2",
        constant: "__RSTEST_BDD_FIXTURES___2",
        pattern: "__RSTEST_BDD_PATTERN___2",
    }
)]
#[case(
    "_1er_pas",
    4,
    ExpectedIdents {
        wrapper: "__rstest_bdd_wrapper__1er_pas_4",
        async_wrapper: "__rstest_bdd_async_wrapper__1er_pas_4",
        constant: "__RSTEST_BDD_FIXTURES__1ER_PAS_4",
        pattern: "__RSTEST_BDD_PATTERN__1ER_PAS_4",
    }
)]
fn generates_ascii_only_idents(
    #[case] raw: &str,
    #[case] id: usize,
    #[case] expected: ExpectedIdents,
) {
    let ident = parse_str::<syn::Ident>(raw).expect("parse identifier");
    let WrapperIdents {
        sync_wrapper,
        async_wrapper,
        const_ident,
        pattern_ident,
    } = generate_wrapper_identifiers(&ident, id);

    // Verify wrapper ident derives from the sanitized base.
    let base = sanitize_ident(&ident.to_string());
    assert!(
        sync_wrapper.to_string().ends_with(&format!("{base}_{id}")),
        "wrapper ident must include sanitized base and id",
    );

    // Exact expectations
    assert_eq!(sync_wrapper.to_string(), expected.wrapper);
    assert_eq!(async_wrapper.to_string(), expected.async_wrapper);
    assert_eq!(const_ident.to_string(), expected.constant);
    assert_eq!(pattern_ident.to_string(), expected.pattern);

    // ASCII-only invariants
    assert!(sync_wrapper.to_string().is_ascii());
    assert!(async_wrapper.to_string().is_ascii());
    assert!(const_ident.to_string().is_ascii());
    assert!(pattern_ident.to_string().is_ascii());
}
