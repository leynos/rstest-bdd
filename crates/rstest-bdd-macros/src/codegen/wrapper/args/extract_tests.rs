//! Unit tests for extracting wrapper argument metadata.

use syn::parse_quote;

use super::*;

fn parse_fn(src: &str) -> syn::ItemFn {
    match syn::parse_str(src) {
        Ok(func) => func,
        Err(err) => panic!("test input should parse: {err}"),
    }
}

fn first_input(func: syn::ItemFn) -> syn::FnArg {
    let Some(input) = func.sig.inputs.into_iter().next() else {
        panic!("test input should contain one argument");
    };
    input
}

#[test]
fn classify_step_or_fixture_reports_pattern_in_error() {
    let mut extracted = ExtractedArgs::default();
    let mut placeholders = HashSet::new();
    let mut ctx = ClassificationContext::new(&mut extracted, &mut placeholders);
    let mut arg: syn::PatType = parse_quote!((value, other): usize);

    let Err(err) = classify_step_or_fixture(&mut ctx, &mut arg) else {
        panic!("non-identifier patterns must error");
    };
    let msg = err.to_string();
    assert!(
        msg.contains("unsupported parameter pattern"),
        "expected the unsupported-pattern diagnostic, got: {msg}"
    );
    assert!(
        msg.contains("value"),
        "expected the tuple binding `value` in the diagnostic, got: {msg}"
    );
    assert!(
        msg.contains("other"),
        "expected the tuple binding `other` in the diagnostic, got: {msg}"
    );
}

#[test]
fn next_typed_argument_reports_pattern_in_error() {
    let src = "fn step((a, b): (i32, i32)) {}";
    let func = parse_fn(src);
    let mut input = first_input(func);

    let err = next_typed_argument(&mut input).expect_err("tuple patterns must error");

    let msg = err.to_string();
    assert!(
        msg.contains("unsupported parameter pattern"),
        "expected the unsupported-pattern diagnostic, got: {msg}"
    );
    assert!(
        msg.contains('a'),
        "expected the tuple binding `a` in the diagnostic, got: {msg}"
    );
    assert!(
        msg.contains('b'),
        "expected the tuple binding `b` in the diagnostic, got: {msg}"
    );

    let Some(expected_start) = src.find("(a, b)") else {
        panic!("test input should contain tuple pattern");
    };
    assert_eq!(
        err.span().start().line,
        1,
        "the tuple pattern error should start on line 1: {msg}"
    );
    assert_eq!(
        err.span().start().column,
        expected_start,
        "the tuple pattern error should start at the tuple pattern"
    );
}

/// Helper to assert that `span_for_pattern` covers the expected region in source.
fn assert_span_covers_pattern(src: &str, expected_pattern: &str, pattern_description: &str) {
    let func = parse_fn(src);
    let arg = first_input(func);
    let syn::FnArg::Typed(pat_ty) = arg else {
        panic!("test input should contain a typed argument");
    };

    let span = span_for_pattern(&pat_ty.pat);
    let Some(expected_start) = src.find(expected_pattern) else {
        panic!("test input should contain {pattern_description}");
    };
    assert_eq!(
        span.start().line,
        1,
        "the span should start on line 1 for {pattern_description}"
    );
    assert_eq!(
        span.end().line,
        1,
        "the span should end on line 1 for {pattern_description}"
    );
    assert_eq!(
        span.start().column,
        expected_start,
        "the span should start at {expected_pattern:?}"
    );
    assert!(
        span.end().column > span.start().column,
        "unexpected span end: {:?}",
        span.end()
    );
}

#[test]
fn span_for_pattern_handles_single_and_multi_token_patterns() {
    assert_span_covers_pattern("fn step(value: i32) {}", "value", "identifier");
    assert_span_covers_pattern(
        "fn step((value, other): (i32, i32)) {}",
        "(value, other)",
        "tuple pattern",
    );
}

#[test]
fn span_for_pattern_points_to_full_destructuring_pattern() {
    let src = "fn step(User { name }: User) {}";
    let func = parse_fn(src);
    let mut input = first_input(func);

    let err =
        next_typed_argument(&mut input).expect_err("struct destructuring patterns must error");

    let Some(pattern_start) = src.find("{ name }") else {
        panic!("test input should contain struct destructuring group");
    };
    assert_eq!(
        err.span().start().line,
        1,
        "the struct pattern error should start on line 1"
    );
    assert_eq!(
        err.span().start().column,
        pattern_start,
        "the struct pattern error should start at the pattern"
    );
    assert!(
        err.span().end().column >= pattern_start + "{ name }".len(),
        "expected span to cover the destructuring group, got {:?}",
        err.span()
    );
    assert!(
        err.span().end().column > err.span().start().column,
        "expected span to cover at least one token"
    );
}

/// Extract the first parameter of a step function source.
fn only_param(source: &str) -> syn::PatType {
    let syn::FnArg::Typed(arg) = first_input(parse_fn(source)) else {
        panic!("expected a typed argument");
    };
    arg
}

/// A reserved-key spelling on a reference outranks the extractor type name,
/// while the owned lookalike boundary (D40) keeps the extractor stage owning
/// owned types with the same spelling.
///
/// `&app::Harness<u32>` has an extractor-looking final segment, but an
/// explicit `#[harness_context]` marker, a legacy
/// `#[from(rstest_bdd_harness_context)]`, or the parameter-named spelling
/// names an ordinary context under the reserved key, so the extractor
/// classifier must decline and let that spelling's classifier accept it. A
/// bare extractor with the marker or legacy key is still an extractor misuse,
/// and a plain reference with no reserved-key spelling keeps the D5 rejection.
/// An owned `app::Harness<u32>` with any reserved-key spelling remains an
/// extractor request; the owned lookalike exception is recorded as D40 and its
/// migration is exercised by the compile-pass fixtures.
#[rstest::rstest]
#[case("fn step(#[harness_context] cx: &app::Harness<u32>) {}", false)]
#[case("fn step(#[harness_context] cx: &app::Harness) {}", false)]
#[case(
    "fn step(#[from(rstest_bdd_harness_context)] cx: &app::Harness<u32>) {}",
    false
)]
#[case("fn step(rstest_bdd_harness_context: &app::Harness<u32>) {}", false)]
#[case("fn step(_rstest_bdd_harness_context: &app::Harness<u32>) {}", false)]
#[case(
    "fn step(_rstest_bdd_harness_context: &mut app::Harness<u32>) {}",
    false
)]
#[case(
    "fn step(_rstest_bdd_harness_context: &app::HarnessMut<u32>) {}",
    false
)]
#[case(
    "fn step(_rstest_bdd_harness_context: &mut app::HarnessMut<u32>) {}",
    false
)]
#[case("fn step(__rstest_bdd_harness_context: &app::Harness<u32>) {}", true)]
#[case("fn step(#[harness_context] cx: Harness<Ctx>) {}", true)]
#[case(
    "fn step(#[from(rstest_bdd_harness_context)] cx: Harness<Ctx>) {}",
    true
)]
#[case("fn step(rstest_bdd_harness_context: Harness<Ctx>) {}", true)]
#[case("fn step(#[harness_context] cx: app::Harness<u32>) {}", true)]
#[case(
    "fn step(#[from(rstest_bdd_harness_context)] cx: app::Harness<u32>) {}",
    true
)]
#[case("fn step(rstest_bdd_harness_context: app::Harness<u32>) {}", true)]
#[case("fn step(cx: &Harness<Ctx>) {}", true)]
#[case("fn step(cx: Harness<Ctx>) {}", true)]
fn reserved_key_spelling_decides_whether_a_reference_defers(
    #[case] source: &str,
    #[case] is_extractor_request: bool,
) {
    let arg = only_param(source);
    assert_eq!(
        extractor_request(&arg, &arg.ty).is_some(),
        is_extractor_request,
        "extractor recognition for {source} should be {is_extractor_request}"
    );
}

#[test]
fn macro_forwarded_reference_spelling_still_defers_for_the_reserved_key() {
    let mut arg = only_param("fn step(#[harness_context] cx: &app::Harness<u32>) {}");
    *arg.ty = syn::Type::Group(syn::TypeGroup {
        attrs: Vec::new(),
        group_token: syn::token::Group::default(),
        elem: Box::new((*arg.ty).clone()),
    });

    assert!(
        extractor_request(&arg, &arg.ty).is_none(),
        "a reserved-key spelling on a macro-forwarded reference must defer"
    );
}
