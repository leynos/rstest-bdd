//! Macro-forwarded reference classification for the legacy harness spellings.
//!
//! A `macro_rules!` `$ty:ty` metavariable reaches the proc macro inside a
//! `syn::Type::Group`. These rows pin that unwrapping preserves both the
//! reference form and the borrow access mode for the marker, legacy, and
//! parameter-named spellings.

use std::collections::HashSet;

use rstest::rstest;
use syn::parse_quote;

use super::{
    super::super::{ExtractedArgs, extract_args, harness_borrow::HarnessAccess},
    HarnessForm,
    tests::{fixture, only_arg},
};

/// Wrap the first parameter's type in the invisible group a `macro_rules!`
/// `$ty:ty` forwarding expansion produces.
fn group_first_parameter_type(func: &mut syn::ItemFn) {
    let Some(syn::FnArg::Typed(arg)) = func.sig.inputs.first_mut() else {
        panic!("expected a typed parameter");
    };
    *arg.ty = syn::Type::Group(syn::TypeGroup {
        attrs: Vec::new(),
        group_token: syn::token::Group::default(),
        elem: Box::new((*arg.ty).clone()),
    });
}

#[rstest]
#[case(
    "fn s(#[harness_context] cx: &Ctx) {}",
    HarnessForm::Reference,
    HarnessAccess::Shared
)]
#[case(
    "fn s(#[harness_context] cx: &mut Ctx) {}",
    HarnessForm::MutReference,
    HarnessAccess::Exclusive
)]
#[case(
    "fn s(#[from(rstest_bdd_harness_context)] cx: &Ctx) {}",
    HarnessForm::Reference,
    HarnessAccess::Shared
)]
#[case(
    "fn s(#[from(rstest_bdd_harness_context)] cx: &mut Ctx) {}",
    HarnessForm::MutReference,
    HarnessAccess::Exclusive
)]
#[case(
    "fn s(rstest_bdd_harness_context: &Ctx) {}",
    HarnessForm::Reference,
    HarnessAccess::Shared
)]
#[case(
    "fn s(rstest_bdd_harness_context: &mut Ctx) {}",
    HarnessForm::MutReference,
    HarnessAccess::Exclusive
)]
fn grouped_reserved_key_references_keep_their_form_and_access(
    #[case] source: &str,
    #[case] expected_form: HarnessForm,
    #[case] expected_access: HarnessAccess,
) {
    let mut func: syn::ItemFn = match syn::parse_str(source) {
        Ok(func) => func,
        Err(err) => panic!("test source should parse as a function: {err}"),
    };
    group_first_parameter_type(&mut func);
    let mut placeholders = HashSet::new();
    let args: ExtractedArgs = match extract_args(&mut func, &mut placeholders) {
        Ok(args) => args,
        Err(err) => panic!("grouped reference should classify: {err}"),
    };
    let (_, name, _, harness) = fixture(only_arg(&args));

    assert_eq!(
        name, "rstest_bdd_harness_context",
        "a grouped reserved-key reference keeps the legacy key"
    );
    let request = harness.expect("a grouped reserved-key reference records a request");
    assert!(
        request.form == expected_form,
        "the grouped reference must keep its reference form"
    );
    assert_eq!(
        request.access, expected_access,
        "the grouped reference must keep its borrow mode"
    );
}

#[test]
fn grouped_mutable_reference_conflicts_with_an_earlier_shared_request() {
    let mut func: syn::ItemFn = parse_quote!(
        fn s(first: Harness<Ctx>, #[from(rstest_bdd_harness_context)] second: &mut Ctx) {}
    );
    let Some(syn::FnArg::Typed(arg)) = func.sig.inputs.iter_mut().nth(1) else {
        panic!("expected a second typed parameter");
    };
    *arg.ty = syn::Type::Group(syn::TypeGroup {
        attrs: Vec::new(),
        group_token: syn::token::Group::default(),
        elem: Box::new((*arg.ty).clone()),
    });
    let mut placeholders = HashSet::new();

    let Err(err) = extract_args(&mut func, &mut placeholders) else {
        panic!("a grouped mutable reference must conflict with the shared request");
    };
    let message = err.to_string();
    assert!(
        message.contains("conflicting harness-context borrows")
            && message.contains("second")
            && message.contains("first"),
        "the conflict diagnostic must name both parameters: {message}"
    );
}
