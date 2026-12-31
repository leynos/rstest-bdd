//! Fixture declaration and reference classification tests.

use super::*;
use crate::codegen::wrapper::args::{
    classify::harness_extractor::{HarnessForm, ParamLabel, harness_request_for_type},
    harness_borrow::HarnessAccess,
};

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

#[rstest]
#[case::shared(
    parse_quote!(&'static u32),
    HarnessForm::Reference,
    HarnessAccess::Shared
)]
#[case::mutable(
    parse_quote!(&'static mut u32),
    HarnessForm::MutReference,
    HarnessAccess::Exclusive
)]
fn gen_fixture_decls_unwraps_grouped_reference_fixtures(
    #[case] inner_ty: syn::Type,
    #[case] expected_form: HarnessForm,
    #[case] expected_access: HarnessAccess,
) {
    let grouped = syn::Type::Group(syn::TypeGroup {
        attrs: Vec::new(),
        group_token: syn::token::Group::default(),
        elem: Box::new(inner_ty),
    });
    let request = harness_request_for_type(&grouped);
    assert!(
        request.form == expected_form,
        "a grouped reference keeps its reference form"
    );
    assert_eq!(
        request.access, expected_access,
        "a grouped reference keeps its borrow mode"
    );
    let fixture = Arg::Fixture {
        pat: ParamLabel::Named(parse_quote!(grouped_ref)),
        name: parse_quote!(grouped_ref),
        ty: grouped,
        harness: Some(request),
    };
    let fixture_refs = [&fixture];
    let bindings = build_bindings(1);
    let bound_fixtures = bind_fixture_args(&fixture_refs, &bindings);
    let ident: syn::Ident = parse_quote!(step_fn);
    let ctx_ident = format_ident!("__rstest_bdd_ctx");

    let tokens = gen_fixture_decls(&bound_fixtures, &ident, &ctx_ident);
    let [declaration] = tokens.as_slice() else {
        panic!("expected one grouped reference declaration");
    };
    let code = declaration.to_string();
    let borrow_call = if expected_form == HarnessForm::Reference {
        quote::quote!(borrow_ref::<u32>).to_string()
    } else {
        quote::quote!(borrow_mut::<u32>).to_string()
    };
    let expected_value = if expected_form == HarnessForm::Reference {
        "value"
    } else {
        "value_mut"
    };
    assert!(
        code.contains(&borrow_call),
        "a grouped reference should borrow its referent via {borrow_call:?}: {code}"
    );
    assert_decl(
        declaration,
        "grouped reference fixture",
        &[borrow_call.as_str(), expected_value],
        &["clone"],
    );
}

#[rstest]
#[case::parenthesized(true)]
#[case::macro_forwarded(false)]
fn gen_fixture_decls_treats_grouped_unsized_referents_as_unsized(#[case] use_paren: bool) {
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
    let reference = syn::Type::Reference(syn::TypeReference {
        attrs: Vec::new(),
        and_token: syn::token::And::default(),
        lifetime: Some(parse_quote!('static)),
        mutability: None,
        elem: Box::new(wrapped_referent),
    });
    let fixture = Arg::Fixture {
        pat: ParamLabel::Named(parse_quote!(str_fixture)),
        name: parse_quote!(str_fixture),
        ty: reference,
        harness: None,
    };
    let fixture_refs = [&fixture];
    let bindings = build_bindings(1);
    let bound_fixtures = bind_fixture_args(&fixture_refs, &bindings);
    let ident: syn::Ident = parse_quote!(step_fn);
    let ctx_ident = format_ident!("__rstest_bdd_ctx");

    let tokens = gen_fixture_decls(&bound_fixtures, &ident, &ctx_ident);
    let [declaration] = tokens.as_slice() else {
        panic!("expected one grouped str declaration");
    };
    assert_decl(
        declaration,
        "grouped str fixture",
        &["borrow_ref", "value"],
        &["FixtureRef", "clone"],
    );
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
#[case(parse_quote!(&str))]
#[case(parse_quote!(&'a str))]
#[case(parse_quote!(&'static str))]
fn is_str_reference_detects_borrowed_str(#[case] ty: syn::Type) {
    assert!(
        is_str_reference(&ty),
        "expected str reference {} to be detected",
        quote::quote!(#ty)
    );
}

#[rstest]
#[case(parse_quote!(String))]
#[case(parse_quote!(&String))]
#[case(parse_quote!(&mut str))]
#[case(parse_quote!(&u8))]
#[case(parse_quote!(&[u8]))]
fn is_str_reference_rejects_non_str_references(#[case] ty: syn::Type) {
    assert!(
        !is_str_reference(&ty),
        "expected non-str-reference {} to be rejected",
        quote::quote!(#ty)
    );
}
