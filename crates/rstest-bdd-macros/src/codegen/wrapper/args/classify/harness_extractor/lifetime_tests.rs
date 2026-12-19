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
#[case("Harness<'a, Ctx<'a>>", "remove the lifetime")]
#[case("Harness<Ctx<'a>>", "remove the lifetime")]
#[case("Harness<Ctx<'_>>", "remove the lifetime")]
#[case("Harness<(Ctx<'a>)>", "remove the lifetime")]
#[case("Harness<(Ctx<'a>,)>", "remove the lifetime")]
#[case("Harness<str>", "unsized")]
#[case("Harness<[u8]>", "unsized")]
#[case("Harness<dyn Tr>", "unsized")]
#[case("HarnessMut<impl Tr>", "unsized")]
#[case("Harness<some::Pair<'static, 'a>>", "remove the lifetime")]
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

#[rstest]
#[case::plain(
    "fn s<'a>(cx: Harness<'a, Ctx<'static>>) {}",
    "Harness<'_, Ctx<'static>>"
)]
#[case::grouped(
    "fn s<'a>(cx: Harness<'a, (Ctx<'static>,)>) {}",
    "Harness<'_, (Ctx<'static>,)>"
)]
fn inner_static_lifetime_is_preserved(#[case] source: &str, #[case] wrapper: &str) {
    let mut func: syn::ItemFn = match syn::parse_str(source) {
        Ok(func) => func,
        Err(err) => panic!("test source should parse: {err}"),
    };
    let expected_func: syn::ItemFn = match syn::parse_str(source) {
        Ok(func) => func,
        Err(err) => panic!("expected source should parse: {err}"),
    };
    let expected_ty: syn::Type = match syn::parse_str(wrapper) {
        Ok(ty) => ty,
        Err(err) => panic!("expected wrapper type should parse: {err}"),
    };
    let mut placeholders = HashSet::new();
    let args: ExtractedArgs = match extract_args(&mut func, &mut placeholders) {
        Ok(args) => args,
        Err(err) => panic!("a static inner lifetime should be accepted: {err}"),
    };

    assert_eq!(
        quote::quote!(#func).to_string(),
        quote::quote!(#expected_func).to_string(),
        "the re-emitted signature must keep the complete context type"
    );
    let (_, _, ty, _) = fixture(only_arg(&args));
    assert_eq!(
        quote::quote!(#ty).to_string(),
        quote::quote!(#expected_ty).to_string(),
        "the wrapper metadata must keep the complete context type"
    );
}

#[test]
fn array_length_labels_are_not_rejected_as_lifetimes() {
    let source = "fn s(cx: Harness<[u8; 'len: { break 'len 4 }]>) {}";
    let mut func: syn::ItemFn = match syn::parse_str(source) {
        Ok(func) => func,
        Err(err) => panic!("test source should parse: {err}"),
    };
    let mut placeholders = HashSet::new();
    let args: ExtractedArgs = match extract_args(&mut func, &mut placeholders) {
        Ok(args) => args,
        Err(err) => panic!("array-length labels are not context lifetimes: {err}"),
    };

    let (_, _, ty, _) = fixture(only_arg(&args));
    let expected: syn::Type = match syn::parse_str("Harness<'_, [u8; 'len: { break 'len 4 }]>") {
        Ok(ty) => ty,
        Err(err) => panic!("expected wrapper type should parse: {err}"),
    };
    assert_eq!(
        quote::quote!(#ty).to_string(),
        quote::quote!(#expected).to_string(),
        "the labelled array length should be preserved"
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
fn extractor_shape_sees_through_macro_forwarded_groups() {
    let inner: syn::Type = parse_quote!(&Harness<Ctx>);
    let grouped = syn::Type::Group(syn::TypeGroup {
        attrs: Vec::new(),
        group_token: syn::token::Group::default(),
        elem: Box::new(inner),
    });

    let request = extractor_shape(&grouped).expect("a grouped reference is still shaped");

    assert!(
        matches!(request.form, HarnessForm::Reference),
        "a macro-forwarded reference is still rejected as a reference"
    );
}

#[test]
fn macro_forwarded_grouped_extractor_is_recognized() {
    let mut func: syn::ItemFn = parse_quote!(
        fn s(cx: Harness<Ctx>) {}
    );
    let Some(syn::FnArg::Typed(arg)) = func.sig.inputs.first_mut() else {
        panic!("expected a typed parameter");
    };
    *arg.ty = syn::Type::Group(syn::TypeGroup {
        attrs: Vec::new(),
        group_token: syn::token::Group::default(),
        elem: Box::new((*arg.ty).clone()),
    });
    let mut placeholders = HashSet::new();
    let args: ExtractedArgs = match extract_args(&mut func, &mut placeholders) {
        Ok(args) => args,
        Err(err) => panic!("a grouped extractor should be recognized: {err}"),
    };
    let (_, name, ty, harness) = fixture(only_arg(&args));
    let expected: syn::Type = match syn::parse_str("Harness<'_, Ctx>") {
        Ok(ty) => ty,
        Err(err) => panic!("expected wrapper type should parse: {err}"),
    };
    assert_eq!(
        name, "rstest_bdd_harness_context",
        "the grouped extractor requests the reserved key"
    );
    assert!(
        matches!(
            harness.map(|request| &request.form),
            Some(HarnessForm::Extractor { .. })
        ),
        "the grouped parameter is an extractor"
    );
    assert_eq!(
        ty, &expected,
        "the wrapper metadata uses the normalized type"
    );
}

#[test]
fn macro_forwarded_grouped_reference_is_rejected() {
    let mut func: syn::ItemFn = parse_quote!(
        fn s(cx: &Harness<Ctx>) {}
    );
    let Some(syn::FnArg::Typed(arg)) = func.sig.inputs.first_mut() else {
        panic!("expected a typed parameter");
    };
    *arg.ty = syn::Type::Group(syn::TypeGroup {
        attrs: Vec::new(),
        group_token: syn::token::Group::default(),
        elem: Box::new((*arg.ty).clone()),
    });
    let mut placeholders = HashSet::new();
    let Err(err) = extract_args(&mut func, &mut placeholders) else {
        panic!("a grouped reference extractor must be rejected");
    };
    assert!(
        err.to_string().contains("taken by reference"),
        "the reference diagnostic should still apply: {err}"
    );
}

#[rstest]
#[case::elided(
    "fn s(cx: Harness<Ctx>) {}",
    "Harness < '_ , Ctx >",
    "Harness<'_ , Ctx>"
)]
#[case::named(
    "fn s<'a>(cx: Harness<'a, Ctx>) {}",
    "Harness < 'a , Ctx >",
    "Harness<'a, Ctx>"
)]
fn the_reemitted_signature_keeps_the_authored_outer_lifetime(
    #[case] source: &str,
    #[case] spaced: &str,
    #[case] compact: &str,
) {
    let mut func: syn::ItemFn = match syn::parse_str(source) {
        Ok(func) => func,
        Err(err) => panic!("test source should parse: {err}"),
    };
    let mut placeholders = HashSet::new();
    let _ = match extract_args(&mut func, &mut placeholders) {
        Ok(args) => args,
        Err(err) => panic!("the signature should classify: {err}"),
    };

    let rendered = quote::quote!(#func).to_string();
    assert!(
        rendered.contains(spaced) || rendered.contains(compact),
        "the re-emitted signature should keep the outer lifetime, got {rendered}"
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

/// The wrapper binder elides the author's named lifetimes but keeps `'static`.
///
/// A reference fixture written `&'a World` beside `Harness<'a, Ctx>` copies
/// the function's lifetime into wrapper-local code that cannot name it, which
/// the compiler rejects as an undeclared lifetime. The binder must therefore
/// carry `'_`, while a `'static` promise stays as written.
#[rstest]
#[case::named_reference("&'a World", "&'_ World")]
#[case::named_mut_reference("&'a mut World", "&'_ mut World")]
#[case::slice_of_named("&'a [World]", "&'_ [World]")]
#[case::generic_argument("Wrap<'a>", "Wrap<'_>")]
#[case::static_stays("&'static World", "&'static World")]
#[case::elided_stays("&'_ World", "&'_ World")]
fn elides_named_lifetimes_in_the_binder(#[case] written: &str, #[case] expected: &str) {
    let ty: syn::Type = match syn::parse_str(written) {
        Ok(ty) => ty,
        Err(error) => panic!("`{written}` should parse as a type: {error}"),
    };
    let expected_ty: syn::Type = match syn::parse_str(expected) {
        Ok(ty) => ty,
        Err(error) => panic!("`{expected}` should parse as a type: {error}"),
    };
    let elided = super::lifetimes::elide_non_static_lifetimes(&ty);
    assert_eq!(
        quote::ToTokens::to_token_stream(&elided).to_string(),
        quote::ToTokens::to_token_stream(&expected_ty).to_string(),
        "the binder for `{written}` should be `{expected}`"
    );
}
