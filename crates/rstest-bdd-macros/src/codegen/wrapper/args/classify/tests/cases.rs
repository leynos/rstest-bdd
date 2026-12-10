//! Argument-classification test cases.

use std::collections::HashSet;

use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::quote;
use rstest::{fixture, rstest};
use syn::{FnArg, parse_quote};

use super::*;

fn ident(name: &str) -> syn::Ident { syn::Ident::new(name, Span::call_site()) }

fn pat_type(tokens: TokenStream2) -> syn::PatType {
    match syn::parse2::<FnArg>(tokens) {
        Ok(FnArg::Typed(arg)) => arg,
        Ok(FnArg::Receiver(_)) => panic!("expected typed argument"),
        Err(err) => panic!("failed to parse argument: {err}"),
    }
}

fn pat_ident(arg: &syn::PatType) -> syn::Ident {
    match arg.pat.as_ref() {
        syn::Pat::Ident(pat) => pat.ident.clone(),
        other => panic!("expected identifier pattern, got {other:?}"),
    }
}

/// Helper to execute `classify_fixture_or_step` and return the results for assertion.
fn execute_classify_fixture_or_step(
    placeholders_init: HashSet<String>,
    arg_tokens: TokenStream2,
    pat_name: &str,
    ty_tokens: TokenStream2,
) -> (ExtractedArgs, bool, HashSet<String>) {
    let mut extracted = ExtractedArgs::default();
    let mut placeholders = placeholders_init;
    let mut arg: syn::PatType = match syn::parse2(arg_tokens) {
        Ok(parsed) => parsed,
        Err(err) => panic!("failed to parse argument: {err}"),
    };
    let pat = ident(pat_name);
    let ty: syn::Type = match syn::parse2(ty_tokens) {
        Ok(parsed) => parsed,
        Err(err) => panic!("failed to parse type: {err}"),
    };

    let mut ctx = ClassificationContext::new(&mut extracted, &mut placeholders);
    let handled = match classify_fixture_or_step(&mut ctx, &mut arg, pat, ty) {
        Ok(handled) => handled,
        Err(err) => panic!("classification should succeed: {err}"),
    };

    (extracted, handled, placeholders)
}

/// Helper to execute classification and assert the parameter matches a placeholder as a step.
fn assert_classifies_as_step(
    placeholders_init: HashSet<String>,
    arg_tokens: TokenStream2,
    pat_name: &str,
    ty_tokens: TokenStream2,
) {
    let (extracted, handled, placeholders) =
        execute_classify_fixture_or_step(placeholders_init, arg_tokens, pat_name, ty_tokens);
    assert!(handled);
    assert!(placeholders.is_empty());
    assert!(matches!(extracted.args.as_slice(), [Arg::Step { .. }]));
}
/// Accumulator holding a `#[step_args]` struct that owns the `blocked`
/// placeholder, for the conflict-guard cases.
#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn step_struct_extracted() -> ExtractedArgs {
    let mut extracted = ExtractedArgs::default();
    let idx = extracted.push(Arg::StepStruct {
        pat: ident("args"),
        ty: parse_quote!(Args),
    });
    extracted.step_struct_idx = Some(idx);
    extracted.blocked_placeholders.insert("blocked".into());
    extracted
}

/// Classify `arg_tokens` against `extracted` and return the rejection message.
///
/// Panics when classification unexpectedly succeeds, so each caller asserts
/// only on the diagnostic it cares about.
fn classification_error(
    mut extracted: ExtractedArgs,
    arg_tokens: TokenStream2,
    pat_name: &str,
    ty_tokens: TokenStream2,
) -> String {
    let mut placeholders = HashSet::new();
    // Parse via `FnArg` so leading attributes are captured on the `PatType`;
    // a bare `PatType` parse would drop them.
    let mut arg = pat_type(arg_tokens);
    let pat = ident(pat_name);
    let ty: syn::Type = match syn::parse2(ty_tokens) {
        Ok(parsed) => parsed,
        Err(err) => panic!("failed to parse type: {err}"),
    };
    let mut ctx = ClassificationContext::new(&mut extracted, &mut placeholders);
    let Err(err) = classify_fixture_or_step(&mut ctx, &mut arg, pat, ty) else {
        panic!("classification should fail for {pat_name}");
    };
    err.to_string()
}

#[path = "basic.rs"]
mod basic;
#[path = "naming.rs"]
mod naming;
#[path = "step_struct.rs"]
mod step_struct;
#[path = "validation.rs"]
mod validation;
