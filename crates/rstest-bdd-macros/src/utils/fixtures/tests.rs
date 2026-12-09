//! Unit tests for fixture binding and extraction from function signatures.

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

#[rstest]
#[case("_world", "world")]
#[case("__world", "_world")]
#[case("world", "world")]
fn resolve_fixture_name_normalizes_param(#[case] input: &str, #[case] expected: &str) {
    let ident = syn::Ident::new(input, proc_macro2::Span::call_site());
    let pat_ty: syn::PatType = parse_quote! { #ident: WorldFixture };
    let name = resolve_fixture_name(&pat_ty).expect("fixture name resolution should succeed");
    assert_eq!(name, expected);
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

#[test]
fn result_fixture_extraction_generates_correct_bindings() {
    let mut sig: syn::Signature = parse_quote! {
        fn scenario(world: Result<MyWorld, String>)
    };
    let (_idents, code) = bind_and_extract(&mut sig).expect("fixture extraction should succeed");
    let prelude_str: String = code.prelude.iter().map(ToString::to_string).collect();
    assert!(
        prelude_str.contains("__rstest_bdd_unwrapped_0"),
        "prelude should contain unwrap binding, got: {prelude_str}"
    );
    assert!(
        prelude_str.contains('?'),
        "prelude should contain ? operator for Result unwrap, got: {prelude_str}"
    );
    let insert_str: String = code.ctx_inserts.iter().map(ToString::to_string).collect();
    assert!(
        insert_str.contains("MyWorld"),
        "context insert should use inner type MyWorld, got: {insert_str}"
    );
    assert!(
        !insert_str.contains("Result"),
        "context insert should not reference Result wrapper, got: {insert_str}"
    );
}

#[test]
fn step_result_fixture_extraction_generates_correct_bindings() {
    let mut sig: syn::Signature = parse_quote! {
        fn scenario(world: StepResult<MyWorld, String>)
    };
    let (_idents, code) = bind_and_extract(&mut sig).expect("fixture extraction should succeed");
    assert!(
        code.has_result_fixtures,
        "StepResult fixture should set has_result_fixtures flag"
    );
    let prelude_str: String = code.prelude.iter().map(ToString::to_string).collect();
    assert!(
        prelude_str.contains("__rstest_bdd_unwrapped_0"),
        "prelude should contain unwrap binding for StepResult, got: {prelude_str}"
    );
    assert!(
        prelude_str.contains('?'),
        "prelude should contain ? operator for StepResult unwrap, got: {prelude_str}"
    );
    let insert_str: String = code.ctx_inserts.iter().map(ToString::to_string).collect();
    assert!(
        insert_str.contains("MyWorld"),
        "context insert should use inner type MyWorld, got: {insert_str}"
    );
    assert!(
        !insert_str.contains("StepResult"),
        "context insert should not reference StepResult wrapper, got: {insert_str}"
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
