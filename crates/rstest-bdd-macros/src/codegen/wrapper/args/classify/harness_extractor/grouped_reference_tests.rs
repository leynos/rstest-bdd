//! Macro-forwarded and parenthesized type classification for the harness
//! extractors and legacy spellings.
//!
//! A `macro_rules!` `$ty:ty` metavariable reaches the proc macro inside a
//! `syn::Type::Group`. These rows pin that unwrapping preserves the reference
//! form and borrow access mode for the marker, legacy, and parameter-named
//! spellings, and that parenthesized or macro-forwarded extractor referents
//! and unsized contexts still receive their targeted diagnostics.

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

/// Wrap the referent of the first parameter's reference in the invisible group
/// a `macro_rules!` `$ty:ty` forwarding expansion produces for `&$view`.
fn group_first_reference_referent(func: &mut syn::ItemFn) {
    let Some(syn::FnArg::Typed(arg)) = func.sig.inputs.first_mut() else {
        panic!("expected a typed parameter");
    };
    let syn::Type::Reference(reference) = &mut *arg.ty else {
        panic!("expected the first parameter to be a reference");
    };
    let referent = (*reference.elem).clone();
    *reference.elem = syn::Type::Group(syn::TypeGroup {
        attrs: Vec::new(),
        group_token: syn::token::Group::default(),
        elem: Box::new(referent),
    });
}

/// Wrap the context argument of the first parameter's extractor in the
/// invisible group a `macro_rules!` `$ty:ty` forwarding expansion produces.
fn group_first_extractor_context(func: &mut syn::ItemFn) {
    let Some(syn::FnArg::Typed(arg)) = func.sig.inputs.first_mut() else {
        panic!("expected a typed parameter");
    };
    let syn::Type::Path(path) = &mut *arg.ty else {
        panic!("expected the first parameter to be a path type");
    };
    let Some(segment) = path.path.segments.last_mut() else {
        panic!("expected an extractor path segment");
    };
    let syn::PathArguments::AngleBracketed(arguments) = &mut segment.arguments else {
        panic!("expected angle-bracketed extractor arguments");
    };
    let mut context = None;
    for argument in &mut arguments.args {
        if let syn::GenericArgument::Type(inner) = argument {
            context = Some(inner);
            break;
        }
    }
    let Some(context) = context else {
        panic!("expected one context type argument");
    };
    let original = context.clone();
    *context = syn::Type::Group(syn::TypeGroup {
        attrs: Vec::new(),
        group_token: syn::token::Group::default(),
        elem: Box::new(original),
    });
}

#[derive(Clone, Copy, Debug)]
enum TypeGrouping {
    None,
    ReferenceReferent,
    ExtractorContext,
}

#[derive(Clone, Copy, Debug)]
struct RejectionCase {
    source: &'static str,
    grouping: TypeGrouping,
    expected: &'static str,
}

fn assert_rejected(case: RejectionCase) {
    let mut func: syn::ItemFn = match syn::parse_str(case.source) {
        Ok(func) => func,
        Err(err) => panic!("test source should parse as a function: {err}"),
    };
    match case.grouping {
        TypeGrouping::None => {}
        TypeGrouping::ReferenceReferent => group_first_reference_referent(&mut func),
        TypeGrouping::ExtractorContext => group_first_extractor_context(&mut func),
    }
    let mut placeholders = HashSet::new();

    let Err(err) = extract_args(&mut func, &mut placeholders) else {
        panic!(
            "expected a diagnostic for `{}` with {:?}",
            case.source, case.grouping
        );
    };
    let message = err.to_string();
    assert!(
        message.contains(case.expected),
        "the diagnostic for `{}` should contain `{}`: {message}",
        case.source,
        case.expected
    );
}

#[rstest]
#[case(RejectionCase {
    source: "fn s(cx: &(Harness<'static, Ctx>)) {}",
    grouping: TypeGrouping::None,
    expected: "taken by reference",
})]
#[case(RejectionCase {
    source: "fn s(cx: &mut (HarnessMut<Ctx>)) {}",
    grouping: TypeGrouping::None,
    expected: "taken by reference",
})]
#[case(RejectionCase {
    source: "fn s(cx: &Harness<Ctx>) {}",
    grouping: TypeGrouping::ReferenceReferent,
    expected: "taken by reference",
})]
#[case(RejectionCase {
    source: "fn s(cx: &mut HarnessMut<Ctx>) {}",
    grouping: TypeGrouping::ReferenceReferent,
    expected: "taken by reference",
})]
fn reference_extractor_shapes_are_rejected(#[case] case: RejectionCase) { assert_rejected(case); }

#[rstest]
#[case(RejectionCase {
    source: "fn s(cx: Harness<([u8])>) {}",
    grouping: TypeGrouping::None,
    expected: "unsized",
})]
#[case(RejectionCase {
    source: "fn s(cx: HarnessMut<(str)>) {}",
    grouping: TypeGrouping::None,
    expected: "unsized",
})]
#[case(RejectionCase {
    source: "fn s(cx: Harness<[u8]>) {}",
    grouping: TypeGrouping::ExtractorContext,
    expected: "unsized",
})]
#[case(RejectionCase {
    source: "fn s(cx: HarnessMut<(str)>) {}",
    grouping: TypeGrouping::ExtractorContext,
    expected: "unsized",
})]
fn unsized_context_shapes_are_rejected(#[case] case: RejectionCase) { assert_rejected(case); }
