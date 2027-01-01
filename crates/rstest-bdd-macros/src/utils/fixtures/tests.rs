//! Unit tests for fixture binding and extraction from function signatures.

use proptest::prelude::*;
use quote::ToTokens;
use rstest::rstest;
use syn::parse_quote;

use super::*;

/// Bind wildcard patterns, then extract the fixture wiring from `sig`.
///
/// Production callers always run the two helpers in this order; the tests use
/// the same sequence so a change to either phase is exercised together.
fn bind_and_extract(
    sig: &mut syn::Signature,
) -> syn::Result<(Vec<syn::Ident>, FixtureBindingCode)> {
    bind_wildcard_fixtures(sig)?;
    extract_function_fixtures(sig)
}

#[test]
fn non_ref_fixture_cell_ident_uses_index() {
    let mut sig: syn::Signature = parse_quote! {
        fn scenario(_state: MyState)
    };
    let (_idents, code) = bind_and_extract(&mut sig).expect("fixture extraction should succeed");
    let prelude = code
        .prelude
        .first()
        .expect("owned fixtures should generate a prelude binding");
    let prelude_str = prelude.to_string();
    assert!(
        prelude_str.contains("__rstest_bdd_cell_0"),
        "cell identifier should use the fixture index for underscore bindings"
    );
    assert!(
        !prelude_str.contains("__rstest_bdd_cell__"),
        "cell identifier should not embed the raw underscore binding"
    );
}

#[test]
fn owned_fixture_postlude_takes_the_value_through_the_cell() {
    let mut sig: syn::Signature = parse_quote! {
        fn scenario(state: MyState)
    };
    let (_idents, code) = bind_and_extract(&mut sig).expect("fixture extraction should succeed");
    let postlude = code
        .postlude
        .first()
        .expect("owned fixtures should generate a postlude binding");
    let postlude_str = postlude.to_string();
    assert!(
        postlude_str.contains("mem :: replace") && postlude_str.contains("borrow_mut"),
        "the postlude must take the fixture value through the cell so the live scope keeps its borrow: {postlude_str}"
    );
    assert!(
        !postlude_str.contains("into_inner"),
        "the postlude must not move the cell while the scenario scope borrows the context: {postlude_str}"
    );
}

#[rstest]
#[case("_world", "world")]
#[case("__world", "_world")]
#[case("world", "world")]
fn resolve_fixture_name_normalizes_param(#[case] input: &str, #[case] expected: &str) {
    let ident = syn::Ident::new(input, proc_macro2::Span::call_site());
    let pat_ty: syn::PatType = parse_quote! { #ident: WorldFixture };
    let name = resolve_fixture_name(&pat_ty).expect("fixture name resolution should succeed");
    assert_eq!(
        name, expected,
        "{input:?} should resolve to the fixture name {expected:?}"
    );
}

#[test]
fn resolve_fixture_name_from_attr_unchanged() {
    let sig: syn::Signature = parse_quote! { fn test(#[from(state)] _world: WorldFixture) };
    let syn::FnArg::Typed(pat_ty) = sig.inputs.first().expect("signature has one arg") else {
        panic!("expected typed argument");
    };
    let name = resolve_fixture_name(pat_ty).expect("fixture name resolution should succeed");
    assert_eq!(name, "state", "#[from] attribute should take precedence");
}

#[rstest]
#[case(parse_quote! { fn scenario(world: Result<MyWorld, String>) }, true)]
#[case(parse_quote! { fn scenario(world: StepResult<MyWorld, String>) }, true)]
#[case(parse_quote! { fn scenario(world: MyWorld) }, false)]
fn result_fixture_flag_reflects_return_type(
    #[case] mut sig: syn::Signature,
    #[case] expected: bool,
) {
    let (_idents, code) = bind_and_extract(&mut sig).expect("fixture extraction should succeed");
    assert_eq!(
        code.has_result_fixtures, expected,
        "has_result_fixtures should be {expected}"
    );
}

#[rstest]
#[case(parse_quote! { fn scenario(world: (&MyWorld)) })]
#[case(parse_quote! { fn scenario(world: (&mut MyWorld)) })]
fn parenthesized_references_are_treated_as_references(#[case] mut sig: syn::Signature) {
    let (_idents, code) = bind_and_extract(&mut sig).expect("fixture extraction should succeed");
    // Parenthesized references should be treated as references, not owned
    // This means they should NOT generate RefCell wrapping in the prelude
    let prelude_str: String = code.prelude.iter().map(ToString::to_string).collect();
    assert!(
        !prelude_str.contains("RefCell"),
        "parenthesized reference should not generate RefCell wrapping, got: {prelude_str}"
    );
    // References are inserted directly without unwrapping
    let insert_str: String = code.ctx_inserts.iter().map(ToString::to_string).collect();
    assert!(
        !insert_str.contains("borrow"),
        "parenthesized reference should not generate borrow calls, got: {insert_str}"
    );
}

#[rstest]
#[case(parse_quote! { fn scenario(world: Result<MyWorld, String>) }, "Result")]
#[case(parse_quote! { fn scenario(world: StepResult<MyWorld, String>) }, "StepResult")]
fn result_like_fixture_extraction_generates_correct_bindings(
    #[case] mut sig: syn::Signature,
    #[case] wrapper: &str,
) {
    let (_idents, code) = bind_and_extract(&mut sig).expect("fixture extraction should succeed");
    assert!(
        code.has_result_fixtures,
        "{wrapper} fixture should set has_result_fixtures flag"
    );
    let prelude_str: String = code.prelude.iter().map(ToString::to_string).collect();
    assert!(
        prelude_str.contains("__rstest_bdd_unwrapped_0"),
        "{wrapper} prelude should contain the unwrap binding, got: {prelude_str}"
    );
    assert!(
        prelude_str.contains('?'),
        "{wrapper} prelude should contain ? for the unwrap, got: {prelude_str}"
    );
    let insert_str: String = code.ctx_inserts.iter().map(ToString::to_string).collect();
    assert!(
        insert_str.contains("MyWorld"),
        "{wrapper} context insert should use inner type MyWorld, got: {insert_str}"
    );
    assert!(
        !insert_str.contains(wrapper),
        "{wrapper} context insert should not reference the wrapper, got: {insert_str}"
    );
}

#[rstest]
#[case(parse_quote! { fn scenario(world: &Result<MyWorld, String>) }, "&Result")]
#[case(parse_quote! { fn scenario(world: &mut Result<MyWorld, String>) }, "&mut Result")]
#[case(parse_quote! { fn scenario(world: &StepResult<MyWorld, String>) }, "&StepResult")]
#[case(parse_quote! { fn scenario(world: &mut StepResult<MyWorld, String>) }, "&mut StepResult")]
#[case(parse_quote! { fn scenario(world: (&Result<MyWorld, String>)) }, "(&Result)")]
#[case(parse_quote! { fn scenario(world: (&mut Result<MyWorld, String>)) }, "(&mut Result)")]
#[case(parse_quote! { fn scenario(world: (&StepResult<MyWorld, String>)) }, "(&StepResult)")]
#[case(parse_quote! { fn scenario(world: (&mut StepResult<MyWorld, String>)) }, "(&mut StepResult)")]
fn borrowed_result_fixture_emits_compile_error(
    #[case] mut sig: syn::Signature,
    #[case] label: &str,
) {
    let Err(err) = bind_and_extract(&mut sig) else {
        panic!("{label} fixture should be rejected")
    };
    let msg = err.to_string();
    assert!(
        msg.contains("borrows a result-like type"),
        "error should mention borrowed result-like type, got: {msg}"
    );
}

#[test]
fn bind_wildcard_fixtures_rewrites_a_from_wildcard() {
    let mut sig: syn::Signature = parse_quote! {
        fn scenario(#[from(state)] _: MyState)
    };
    bind_wildcard_fixtures(&mut sig).expect("binding a wildcard fixture should succeed");

    let syn::FnArg::Typed(pat_ty) = sig.inputs.first().expect("signature has one arg") else {
        panic!("expected typed argument");
    };
    let syn::Pat::Ident(binding) = &*pat_ty.pat else {
        panic!("wildcard should be rewritten to an identifier");
    };
    assert_eq!(
        binding.ident.to_string(),
        "__rstest_bdd_fixture_0",
        "wildcard should use the per-typed-parameter index"
    );

    let (idents, code) =
        extract_function_fixtures(&sig).expect("fixture extraction should succeed");
    assert_eq!(
        idents.first().map(ToString::to_string).as_deref(),
        Some("__rstest_bdd_fixture_0"),
        "extraction should read the bound identifier"
    );
    let insert_str: String = code.ctx_inserts.iter().map(ToString::to_string).collect();
    assert!(
        insert_str.contains("state"),
        "#[from] should remain the fixture name source, got: {insert_str}"
    );
}

#[test]
fn bind_wildcard_fixtures_rejects_a_bare_wildcard() {
    let mut sig: syn::Signature = parse_quote! { fn scenario(_: MyState) };
    let Err(err) = bind_wildcard_fixtures(&mut sig) else {
        panic!("a wildcard without #[from(...)] should be rejected")
    };
    let msg = err.to_string();
    assert!(
        msg.contains("must specify the source with #[from(...)]"),
        "error should name the missing fixture source, got: {msg}"
    );
}

#[test]
fn bind_wildcard_fixtures_rejects_an_unsupported_pattern() {
    let mut sig: syn::Signature = parse_quote! {
        fn scenario(#[from(state)] (left, right): (u32, u32))
    };
    let Err(err) = bind_wildcard_fixtures(&mut sig) else {
        panic!("a tuple pattern should be rejected even with #[from(...)]")
    };
    let msg = err.to_string();
    assert!(
        msg.contains("must bind to an identifier"),
        "error should require an identifier binding, got: {msg}"
    );
}

#[test]
fn extract_function_fixtures_does_not_mutate_the_signature() {
    let mut sig: syn::Signature = parse_quote! {
        fn scenario(#[from(state)] _: MyState)
    };
    bind_wildcard_fixtures(&mut sig).expect("binding a wildcard fixture should succeed");
    let before = sig.clone();

    let _ = extract_function_fixtures(&sig).expect("fixture extraction should succeed");

    assert_eq!(
        sig, before,
        "extract_function_fixtures must not rewrite the signature"
    );
}

/// Fixture parameter form exercised by the binding property.
#[derive(Debug, Clone, Copy)]
enum ParamForm {
    /// A named binding, which binding must leave untouched.
    Named,
    /// A wildcard with `#[from(...)]`, which binding must rewrite.
    Wildcard,
}

/// Build a scenario signature from `forms` and the patterns binding should
/// produce.
fn signature_for(forms: &[ParamForm]) -> (syn::Signature, Vec<String>) {
    let mut params = Vec::with_capacity(forms.len());
    let mut expected = Vec::with_capacity(forms.len());

    for (index, form) in forms.iter().enumerate() {
        match form {
            ParamForm::Named => {
                params.push(format!("fixture_{index}: u32"));
                expected.push(format!("fixture_{index}"));
            }
            ParamForm::Wildcard => {
                params.push(format!("#[from(fixture_{index})] _: u32"));
                expected.push(format!("__rstest_bdd_fixture_{index}"));
            }
        }
    }

    let source = format!("fn scenario({})", params.join(", "));
    let sig =
        syn::parse_str::<syn::Signature>(&source).expect("generated signature source should parse");
    (sig, expected)
}

/// Render each typed fixture parameter's binding pattern.
fn binding_patterns(sig: &syn::Signature) -> Vec<String> {
    sig.inputs
        .iter()
        .filter_map(|input| match input {
            syn::FnArg::Typed(pat_ty) => Some(pat_ty.pat.to_token_stream().to_string()),
            syn::FnArg::Receiver(_) => None,
        })
        .collect()
}

proptest! {
    /// Binding rewrites exactly the supported wildcards, keeps named bindings,
    /// is idempotent, and leaves the extractor reading the same identifiers.
    #[test]
    fn binding_rewrites_only_supported_wildcards(
        forms in prop::collection::vec(
            prop_oneof![Just(ParamForm::Named), Just(ParamForm::Wildcard)],
            0..8,
        ),
    ) {
        let (mut sig, expected) = signature_for(&forms);

        bind_wildcard_fixtures(&mut sig)
            .expect("supported fixture parameters should bind");
        prop_assert_eq!(binding_patterns(&sig), expected.clone());

        let bound = sig.clone();
        bind_wildcard_fixtures(&mut sig)
            .expect("rebinding an already bound signature should succeed");
        prop_assert!(sig == bound, "rebinding must be idempotent");

        let (idents, _code) = extract_function_fixtures(&sig)
            .expect("the bound signature should extract");
        let actual: Vec<String> = idents.iter().map(ToString::to_string).collect();
        prop_assert_eq!(actual, expected);
    }
}
