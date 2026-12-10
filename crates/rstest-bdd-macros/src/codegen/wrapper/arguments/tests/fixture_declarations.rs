//! Fixture declaration and reference classification tests.

use super::*;
use crate::codegen::wrapper::args::classify::harness_extractor::ParamLabel;

#[test]
fn gen_fixture_decls_handles_reference_types() {
    let fixtures = [
        Arg::Fixture {
            pat: ParamLabel::Named(parse_quote!(owned_fixture)),
            name: parse_quote!(owned_fixture),
            ty: parse_quote!(String),
            harness: None,
        },
        Arg::Fixture {
            pat: ParamLabel::Named(parse_quote!(str_fixture)),
            name: parse_quote!(str_fixture),
            ty: parse_quote!(&'static str),
            harness: None,
        },
        Arg::Fixture {
            pat: ParamLabel::Named(parse_quote!(bytes_fixture)),
            name: parse_quote!(bytes_fixture),
            ty: parse_quote!(&'static [u8]),
            harness: None,
        },
        Arg::Fixture {
            pat: ParamLabel::Named(parse_quote!(mut_fixture)),
            name: parse_quote!(mut_fixture),
            ty: parse_quote!(&'static mut u32),
            harness: None,
        },
        Arg::Fixture {
            pat: ParamLabel::Named(parse_quote!(cell_fixture)),
            name: parse_quote!(cell_fixture),
            ty: parse_quote!(&std::cell::RefCell<u32>),
            harness: None,
        },
    ];
    let ident: syn::Ident = parse_quote!(step_fn);
    let ctx_ident = format_ident!("__rstest_bdd_ctx");
    let fixture_refs: Vec<_> = fixtures.iter().collect();
    let bindings = build_bindings(fixture_refs.len());
    let bound_fixtures = bind_fixture_args(&fixture_refs, &bindings);
    let tokens = gen_fixture_decls(&bound_fixtures, &ident, &ctx_ident);
    let [owned, str_ref, bytes_ref, mut_ref, cell_ref] = tokens.as_slice() else {
        panic!("expected five fixture declarations");
    };

    assert_decl(owned, "owned fixture", &["clone"], &[]);
    assert_decl(str_ref, "&str fixture", &["value"], &["clone"]);
    assert_decl(bytes_ref, "&[u8] fixture", &["value"], &["clone"]);
    assert_decl(mut_ref, "&mut fixture", &["borrow_mut", "value_mut"], &[]);
    assert_decl(cell_ref, "RefCell fixture", &[], &["cloned", "copied"]);
}

/// Assert a generated fixture declaration contains and omits the given fragments.
fn assert_decl(
    declaration: &proc_macro2::TokenStream,
    description: &str,
    expected: &[&str],
    forbidden: &[&str],
) {
    let code = declaration.to_string();
    for fragment in expected {
        assert!(
            code.contains(fragment),
            "{description} should contain {fragment:?}: {code}"
        );
    }
    for fragment in forbidden {
        assert!(
            !code.contains(fragment),
            "{description} should not contain {fragment:?}: {code}"
        );
    }
}

#[test]
fn step_error_tokens_embed_variant_and_message() {
    let variant: syn::Ident = parse_quote!(ExecutionError);
    let pattern: syn::LitStr = parse_quote!("pattern");
    let ident: syn::Ident = parse_quote!(step_fn);
    let message = quote! { "failure".to_string() };

    let tokens = step_error_tokens(&variant, &pattern, &ident, &message).to_string();

    assert!(tokens.contains("StepError :: ExecutionError"));
    assert!(tokens.contains("pattern :"));
    assert!(tokens.contains("function :"));
    assert!(tokens.contains("message :"));
    assert!(tokens.contains(r#""failure""#));
}

#[rstest]
#[case(parse_quote!(&str), "&str")]
#[case(parse_quote!(&'a str), "&'a str")]
#[case(parse_quote!(&'static str), "&'static str")]
fn is_str_reference_detects_borrowed_str(#[case] ty: syn::Type, #[case] description: &str) {
    assert!(is_str_reference(&ty), "{description} should be detected");
}

#[rstest]
#[case(parse_quote!(String), "String should not be detected as &str")]
#[case(parse_quote!(&String), "&String should not be detected as &str")]
#[case(parse_quote!(&mut str), "&mut str should not be supported")]
#[case(parse_quote!(&u8), "&u8 should not be detected as &str")]
#[case(parse_quote!(&[u8]), "&[u8] should not be detected as &str")]
fn is_str_reference_rejects_non_str_references(#[case] ty: syn::Type, #[case] reason: &str) {
    assert!(!is_str_reference(&ty), "{reason}");
}
