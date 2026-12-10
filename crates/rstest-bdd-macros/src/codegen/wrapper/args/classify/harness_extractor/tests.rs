//! Recognition and validation tables for the harness-extractor classifier.
//!
//! Each row fixes the expected class when it is written, so a mutation that
//! widens recognition fails a named row rather than passing vacuously.

use std::collections::HashSet;

use rstest::rstest;
use syn::parse_quote;

use super::{
    super::super::{Arg, ExtractedArgs, extract_args, harness_borrow::HarnessAccess},
    HarnessForm,
    ParamLabel,
};

/// Parse and classify a one-parameter step, returning the accumulated state.
pub(super) fn extract(source: &str, placeholders: &[&str]) -> ExtractedArgs {
    let mut func: syn::ItemFn = match syn::parse_str(source) {
        Ok(func) => func,
        Err(err) => panic!("test source should parse as a function: {err}"),
    };
    let mut placeholders: HashSet<String> =
        placeholders.iter().map(|name| (*name).to_owned()).collect();
    match extract_args(&mut func, &mut placeholders) {
        Ok(args) => args,
        Err(err) => panic!("classification should succeed: {err}"),
    }
}

/// The single classified argument.
pub(super) fn only_arg(args: &ExtractedArgs) -> &Arg {
    let [arg] = args.args.as_slice() else {
        panic!("expected exactly one argument, got {}", args.args.len());
    };
    arg
}

/// Destructure a fixture argument, failing loudly for another variant.
pub(super) fn fixture(
    arg: &Arg,
) -> (
    &ParamLabel,
    &syn::Ident,
    &syn::Type,
    Option<&super::HarnessRequest>,
) {
    match arg {
        Arg::Fixture {
            pat,
            name,
            ty,
            harness,
        } => (pat, name, ty, harness.as_ref()),
        other => panic!("expected a fixture, got {other:?}"),
    }
}

/// A step source with one parameter of `ty`, without a `#[from]` opt-out.
pub(super) fn step_with(ty: &str) -> String { format!("fn s(cx: {ty}) {{}}") }

#[rstest]
#[case("Harness<Ctx>", "Harness<'_, Ctx>", HarnessAccess::Shared)]
#[case(
    "rstest_bdd::Harness<Ctx>",
    "rstest_bdd::Harness<'_, Ctx>",
    HarnessAccess::Shared
)]
#[case(
    "::rstest_bdd::Harness<Ctx>",
    "::rstest_bdd::Harness<'_, Ctx>",
    HarnessAccess::Shared
)]
#[case(
    "rstest_bdd::prelude::Harness<Ctx>",
    "rstest_bdd::prelude::Harness<'_, Ctx>",
    HarnessAccess::Shared
)]
#[case(
    "some_module::Harness<Ctx>",
    "some_module::Harness<'_, Ctx>",
    HarnessAccess::Shared
)]
#[case("HarnessMut<Ctx>", "HarnessMut<'_, Ctx>", HarnessAccess::Exclusive)]
#[case(
    "rstest_bdd::HarnessMut<Ctx>",
    "rstest_bdd::HarnessMut<'_, Ctx>",
    HarnessAccess::Exclusive
)]
#[case("Harness<'_, Ctx>", "Harness<'_, Ctx>", HarnessAccess::Shared)]
#[case("Harness<'a, Ctx>", "Harness<'_, Ctx>", HarnessAccess::Shared)]
fn recognized_extractor_shapes(
    #[case] written: &str,
    #[case] wrapper_ty: &str,
    #[case] expected_access: HarnessAccess,
) {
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
    let args: ExtractedArgs = match extract_args(&mut func, &mut placeholders) {
        Ok(args) => args,
        Err(err) => panic!("{written} should be recognized: {err}"),
    };
    let (label, name, ty, harness) = fixture(only_arg(&args));
    let expected_ty: syn::Type = match syn::parse_str(wrapper_ty) {
        Ok(ty) => ty,
        Err(err) => panic!("expected wrapper type should parse: {err}"),
    };
    assert!(
        matches!(label, ParamLabel::Named(ident) if ident == "cx"),
        "the label should be the parameter name"
    );
    assert_eq!(
        name, &"rstest_bdd_harness_context",
        "an extractor requests the reserved key"
    );
    assert_eq!(ty, &expected_ty, "the wrapper type is outer-normalized");
    let request = harness.expect("an extractor records a harness request");
    assert_eq!(request.access, expected_access, "access mode by view type");
    assert!(
        matches!(request.form, HarnessForm::Extractor { .. }),
        "the form should be an extractor"
    );
}

#[rstest]
#[case("Harnesses<Ctx>")]
#[case("MyHarness<Ctx>")]
#[case("Harness")]
#[case("Harness<A, B>")]
#[case("Harness<'a>")]
#[case("Harness<'a, 'b, Ctx>")]
#[case("<X as Tr>::Harness<Ctx>")]
#[case("Option<Harness<Ctx>>")]
#[case("Vec<Harness<Ctx>>")]
fn non_extractor_shapes_are_ordinary_fixtures(#[case] written: &str) {
    let source = if written.contains("'b") {
        format!("fn s<'a, 'b, X, Tr>(cx: {written}) {{}}")
    } else if written.contains("'a") || written.contains("<X as") {
        format!("fn s<'a, X, Tr>(cx: {written}) {{}}")
    } else {
        step_with(written)
    };
    let mut func: syn::ItemFn = match syn::parse_str(&source) {
        Ok(func) => func,
        Err(err) => panic!("test source should parse: {err}"),
    };
    let mut placeholders = HashSet::new();
    let args: ExtractedArgs = match extract_args(&mut func, &mut placeholders) {
        Ok(args) => args,
        Err(err) => panic!("{written} should fall through to the fixture pipeline: {err}"),
    };
    let (_, name, ty, harness) = fixture(only_arg(&args));
    assert_eq!(name, "cx", "an ordinary fixture keeps the parameter name");
    let expected: syn::Type = match syn::parse_str(written) {
        Ok(ty) => ty,
        Err(err) => panic!("expected type should parse: {err}"),
    };
    assert_eq!(ty, &expected, "the ordinary fixture keeps its written type");
    assert!(harness.is_none(), "no harness request is recorded");
}

#[test]
fn extractor_behind_a_reference_is_rejected() {
    let mut func: syn::ItemFn = parse_quote!(
        fn s(cx: &Harness<Ctx>) {}
    );
    let mut placeholders = HashSet::new();

    let err: syn::Error = match extract_args(&mut func, &mut placeholders) {
        Err(err) => err,
        Ok(_) => panic!("a reference to an extractor must be rejected"),
    };

    assert!(
        err.to_string().contains("taken by value"),
        "the diagnostic should explain the by-value form: {err}"
    );
}

#[test]
fn extractor_behind_a_mutable_reference_is_rejected() {
    let mut func: syn::ItemFn = parse_quote!(
        fn s(cx: &mut HarnessMut<Ctx>) {}
    );
    let mut placeholders = HashSet::new();

    let err: syn::Error = match extract_args(&mut func, &mut placeholders) {
        Err(err) => err,
        Ok(_) => panic!("a mutable reference to an extractor must be rejected"),
    };

    assert!(
        err.to_string().contains("taken by value"),
        "the diagnostic should explain the by-value form: {err}"
    );
}

#[rstest]
#[case("#[from] cx: Harness<Ctx>")]
#[case("#[from(other)] cx: Harness<Ctx>")]
fn from_opt_out_makes_an_ordinary_fixture(#[case] parameter: &str) {
    let source = format!("fn s({parameter}) {{}}");
    let mut func: syn::ItemFn = match syn::parse_str(&source) {
        Ok(func) => func,
        Err(err) => panic!("test source should parse: {err}"),
    };
    let mut placeholders = HashSet::new();
    let args: ExtractedArgs = match extract_args(&mut func, &mut placeholders) {
        Ok(args) => args,
        Err(err) => panic!("an opt-out should classify as a fixture: {err}"),
    };
    let (_, name, ty, harness) = fixture(only_arg(&args));
    let expected_name = if parameter.contains("other") {
        "other"
    } else {
        "cx"
    };
    assert_eq!(name, expected_name, "the opt-out name resolves normally");
    let expected_ty: syn::Type = match syn::parse_str("Harness<Ctx>") {
        Ok(ty) => ty,
        Err(err) => panic!("expected type should parse: {err}"),
    };
    assert_eq!(ty, &expected_ty, "the opt-out keeps the written type");
    assert!(harness.is_none(), "an opt-out never records a request");
}

#[rstest]
#[case("#[harness_context] cx: Harness<Ctx>")]
#[case("#[step_args] cx: Harness<Ctx>")]
#[case("#[datatable] cx: Harness<Ctx>")]
#[case("#[from(rstest_bdd_harness_context)] cx: Harness<Ctx>")]
fn reserved_attribute_combinations_are_rejected(#[case] parameter: &str) {
    let source = format!("fn s({parameter}) {{}}");
    let mut func: syn::ItemFn = match syn::parse_str(&source) {
        Ok(func) => func,
        Err(err) => panic!("test source should parse: {err}"),
    };
    let mut placeholders = HashSet::new();

    let err: syn::Error = match extract_args(&mut func, &mut placeholders) {
        Err(err) => err,
        Ok(_) => panic!("{parameter} must be rejected"),
    };

    let message = err.to_string();
    assert!(
        message.contains("cannot be combined"),
        "the diagnostic should name the combination: {message}"
    );
}

#[test]
fn extractor_bound_to_a_placeholder_is_rejected() {
    let mut func: syn::ItemFn = parse_quote!(
        fn s(cx: Harness<Ctx>) {}
    );
    let mut placeholders = HashSet::from(["cx".to_owned()]);

    let err: syn::Error = match extract_args(&mut func, &mut placeholders) {
        Err(err) => err,
        Ok(_) => panic!("an extractor cannot bind a placeholder"),
    };

    assert!(
        err.to_string().contains("placeholder"),
        "the diagnostic should name the placeholder: {err}"
    );
}

#[rstest]
#[case("datatable")]
#[case("docstring")]
fn reserved_parameter_names_are_rejected(#[case] name: &str) {
    let source = format!("fn s({name}: Harness<Ctx>) {{}}");
    let mut func: syn::ItemFn = match syn::parse_str(&source) {
        Ok(func) => func,
        Err(err) => panic!("test source should parse: {err}"),
    };
    let mut placeholders = HashSet::new();

    let err: syn::Error = match extract_args(&mut func, &mut placeholders) {
        Err(err) => err,
        Ok(_) => panic!("the reserved name {name} must be rejected"),
    };

    assert!(
        err.to_string().contains("reserved"),
        "the diagnostic should say the name is reserved: {err}"
    );
}

#[test]
fn wildcard_extractors_are_admitted_with_positional_labels() {
    let mut func: syn::ItemFn = parse_quote!(
        fn s(_: Harness<Ctx>, second: Harness<Ctx>) {}
    );
    let mut placeholders = HashSet::new();
    let args: ExtractedArgs = match extract_args(&mut func, &mut placeholders) {
        Ok(args) => args,
        Err(err) => panic!("wildcard extractors should be admitted: {err}"),
    };

    let first = fixture(only_nth(&args, 0));
    let second = fixture(only_nth(&args, 1));
    assert!(
        matches!(first.0, ParamLabel::Wildcard { position: 1, .. }),
        "the wildcard label carries its one-based position"
    );
    assert!(
        matches!(second.0, ParamLabel::Named(ident) if ident == "second"),
        "a named extractor keeps its identifier"
    );
}

/// The argument at `index`.
fn only_nth(args: &ExtractedArgs, index: usize) -> &Arg {
    let Some(arg) = args.args.get(index) else {
        panic!("expected argument at {index}");
    };
    arg
}

#[test]
fn wildcard_on_an_ordinary_fixture_keeps_the_unsupported_pattern_error() {
    let mut func: syn::ItemFn = parse_quote!(
        fn s(_: World) {}
    );
    let mut placeholders = HashSet::new();

    let err: syn::Error = match extract_args(&mut func, &mut placeholders) {
        Err(err) => err,
        Ok(_) => panic!("a wildcard ordinary fixture must keep today's error"),
    };

    assert!(
        err.to_string().contains("unsupported parameter pattern"),
        "the existing diagnostic should be preserved: {err}"
    );
}

#[test]
fn parameter_labels_compare_by_name_and_position() {
    let wildcard = |position: usize| ParamLabel::Wildcard {
        position,
        span: proc_macro2::Span::call_site(),
    };
    let named =
        |name: &str| ParamLabel::Named(syn::Ident::new(name, proc_macro2::Span::call_site()));

    let first = wildcard(1);
    let same = wildcard(1);
    let later = wildcard(2);
    assert_eq!(
        first, same,
        "wildcards at the same position are the same label"
    );
    assert_ne!(
        first, later,
        "wildcards at different positions are different labels"
    );
    let cx = named("cx");
    let cx_again = named("cx");
    let other = named("other");
    assert_eq!(cx, cx_again, "named labels compare by identifier");
    assert_ne!(cx, other, "different names are different labels");
    assert_ne!(cx, first, "a named label never equals a wildcard");
    assert_ne!(first, cx, "a wildcard never equals a named label");
}
