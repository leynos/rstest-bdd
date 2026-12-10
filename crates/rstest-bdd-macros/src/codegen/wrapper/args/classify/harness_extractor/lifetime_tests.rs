//! Lifetime, size, and reference-shape validation rows.
//!
//! These rows cover the type-level rules D18 and D20: only the outer borrow
//! lifetime is rewritten, `'static` outer and named inner lifetimes are
//! rejected, unsized contexts are rejected, and a reference to an extractor is
//! still recognized so it can be refused with a targeted diagnostic.

use std::collections::HashSet;

use rstest::rstest;
use syn::parse_quote;

use super::{
    super::super::{ExtractedArgs, extract_args},
    HarnessForm,
    extractor_shape,
    tests::{fixture, only_arg, step_with},
};

#[rstest]
#[case("Harness<'static, Ctx>", "'static")]
#[case("Harness<'a, Ctx<'a>>", "named lifetime")]
#[case("Harness<Ctx<'a>>", "named lifetime")]
#[case("Harness<str>", "unsized")]
#[case("Harness<[u8]>", "unsized")]
#[case("Harness<dyn Tr>", "unsized")]
#[case("HarnessMut<impl Tr>", "unsized")]
#[case("Harness<some::Pair<'static, 'a>>", "named lifetime")]
fn invalid_context_types_are_rejected(#[case] written: &str, #[case] expected: &str) {
    let source = if written.contains("'a") {
        format!("fn s<'a>(cx: {written}) {{}}")
    } else {
        step_with(written)
    };
    let mut func: syn::ItemFn = match syn::parse_str(&source) {
        Ok(func) => func,
        Err(err) => panic!("test source should parse: {err}"),
    };
    let mut placeholders = HashSet::new();

    let err: syn::Error = match extract_args(&mut func, &mut placeholders) {
        Err(err) => err,
        Ok(_) => panic!("{written} must be rejected"),
    };

    assert!(
        err.to_string().contains(expected),
        "the diagnostic should mention {expected}: {err}"
    );
}

#[test]
fn inner_static_lifetime_is_preserved() {
    let mut func: syn::ItemFn = parse_quote!(
        fn s<'a>(cx: Harness<'a, Ctx<'static>>) {}
    );
    let mut placeholders = HashSet::new();
    let args: ExtractedArgs = match extract_args(&mut func, &mut placeholders) {
        Ok(args) => args,
        Err(err) => panic!("a static inner lifetime should be accepted: {err}"),
    };

    let (_, _, ty, _) = fixture(only_arg(&args));
    let rendered = quote::quote!(#ty).to_string();
    assert!(
        rendered.contains("Ctx < 'static >") || rendered.contains("Ctx<'static>"),
        "the inner 'static must be preserved, got {rendered}"
    );
}

#[test]
fn extractor_shape_sees_through_references() {
    let ty: syn::Type = parse_quote!(&Harness<Ctx>);

    let request = extractor_shape(&ty).expect("a referenced extractor is still shaped");

    assert!(
        matches!(request.form, HarnessForm::Reference),
        "the form records that the extractor sits behind a reference"
    );
}

#[test]
fn elided_outer_lifetime_is_inserted_in_the_user_signature() {
    let mut func: syn::ItemFn = parse_quote!(
        fn s(cx: Harness<Ctx>) {}
    );
    let mut placeholders = HashSet::new();
    let _ = match extract_args(&mut func, &mut placeholders) {
        Ok(args) => args,
        Err(err) => panic!("the elided spelling should classify: {err}"),
    };

    let rendered = quote::quote!(#func).to_string();
    assert!(
        rendered.contains("Harness < '_ , Ctx >") || rendered.contains("Harness<'_ , Ctx>"),
        "the re-emitted signature should carry `'_`, got {rendered}"
    );
}

#[test]
fn binding_patterns_are_reemitted_verbatim() {
    let mut func: syn::ItemFn = parse_quote!(
        fn s(
            mut cx: Harness<Ctx>,
            _ignored: Harness<Ctx>,
            _: Harness<Ctx>,
            ref last: Harness<Ctx>,
        ) {
        }
    );
    // The only permitted difference is D20's inserted `'_` in each extractor
    // type; every binding pattern must survive token-for-token. All four views
    // are shared so the borrow-compatibility check accepts the signature; the
    // patterns, not the access modes, are what this test pins.
    let expected: syn::ItemFn = parse_quote!(
        fn s(
            mut cx: Harness<'_, Ctx>,
            _ignored: Harness<'_, Ctx>,
            _: Harness<'_, Ctx>,
            ref last: Harness<'_, Ctx>,
        ) {
        }
    );
    let mut placeholders = HashSet::new();
    let args: ExtractedArgs = match extract_args(&mut func, &mut placeholders) {
        Ok(args) => args,
        Err(err) => panic!("the patterns should classify: {err}"),
    };

    assert_eq!(
        quote::quote!(#func).to_string(),
        quote::quote!(#expected).to_string(),
        "extraction must not rewrite any binding pattern"
    );
    assert_eq!(args.args.len(), 4, "all four parameters are fixtures");
}

#[test]
fn named_outer_lifetime_is_left_as_written() {
    let mut func: syn::ItemFn = parse_quote!(
        fn s<'a>(cx: Harness<'a, Ctx>) {}
    );
    let mut placeholders = HashSet::new();
    let _ = match extract_args(&mut func, &mut placeholders) {
        Ok(args) => args,
        Err(err) => panic!("a named outer lifetime should classify: {err}"),
    };

    let rendered = quote::quote!(#func).to_string();
    assert!(
        rendered.contains("Harness < 'a , Ctx >") || rendered.contains("Harness<'a, Ctx>"),
        "the author's named lifetime must be preserved, got {rendered}"
    );
}

#[test]
fn user_type_rejects_the_static_outer_lifetime_at_its_span() {
    let source = "Harness<'static, Ctx>";
    let ty: syn::Type = match syn::parse_str(source) {
        Ok(ty) => ty,
        Err(err) => panic!("test type should parse: {err}"),
    };
    let Some(shape) = super::lifetimes::parse(&ty) else {
        panic!("the static form is still extractor-shaped");
    };
    let Err(err) = super::lifetimes::user_type(&shape) else {
        panic!("user_type must reject an explicit 'static outer lifetime");
    };

    assert!(
        err.to_string().contains("'static"),
        "the diagnostic should name 'static: {err}"
    );
    let Some(expected) = source.find("'static") else {
        panic!("the source should contain the lifetime");
    };
    assert_eq!(
        err.span().start().column,
        expected,
        "the error should be spanned at the lifetime, not the context type"
    );
}
