//! Fixture-name normalization tests.

// Relative because `args/mod.rs` is included by `#[path]` in the standalone
// `tests/args.rs` crate, where `crate::codegen` does not exist.
use super::{super::super::harness_extractor::ParamLabel, *};

#[test]
fn classify_fixture_or_step_matches_underscore_prefixed_param_to_placeholder() {
    assert_classifies_as_step(
        HashSet::from(["value".to_owned()]),
        quote!(_value: String),
        "_value",
        quote!(String),
    );
}

#[test]
fn classify_fixture_or_step_double_underscore_matches_single_underscore_placeholder() {
    assert_classifies_as_step(
        HashSet::from(["_value".to_owned()]),
        quote!(__value: String),
        "__value",
        quote!(String),
    );
}

#[test]
fn classify_fixture_or_step_double_underscore_does_not_match_plain_placeholder() {
    // Placeholder set only contains "value"; "__value" should NOT be classified as a step
    // and "value" should remain in the placeholder set (it is unmatched).
    let (extracted, handled, placeholders) = execute_classify_fixture_or_step(
        HashSet::from(["value".to_owned()]),
        quote!(__value: String),
        "__value",
        quote!(String),
    );
    assert!(handled);
    // Should be classified as a fixture since "__value" normalizes to "_value", not "value"
    assert!(matches!(extracted.args.as_slice(), [Arg::Fixture { .. }]));
    // "value" placeholder remains unconsumed
    assert!(placeholders.contains("value"));
}

#[rstest]
#[case("world: usize", "world", "world", "world")]
#[case("_world: usize", "_world", "_world", "world")]
#[case("__world: usize", "__world", "__world", "_world")]
fn classify_fixture_or_step_normalizes_implicit_fixture_name(
    #[case] arg_str: &str,
    #[case] param_name: &str,
    #[case] expected_pat: &str,
    #[case] expected_name: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let arg_tokens: TokenStream2 = arg_str.parse()?;
    let (extracted, handled, _) =
        execute_classify_fixture_or_step(HashSet::new(), arg_tokens, param_name, quote!(usize));
    let expected_pat = ident(expected_pat);
    let expected_name = ident(expected_name);

    assert!(handled, "the argument should classify as a fixture");
    assert!(
        matches!(
            extracted.args.as_slice(),
            [Arg::Fixture { pat, name, .. }]
            if matches!(pat, ParamLabel::Named(label_ident) if label_ident == &expected_pat)
                && name == &expected_name
        ),
        concat!(
            "expected one fixture labelled `{expected_pat}` named ",
            "`{expected_name}`, got {} arguments",
        ),
        extracted.args.len(),
        expected_pat = expected_pat,
        expected_name = expected_name,
    );

    Ok(())
}

#[test]
fn classify_fixture_or_step_uses_parameter_span_for_normalized_fixture_name() {
    let mut extracted = ExtractedArgs::default();
    let mut placeholders = HashSet::new();
    let mut arg = pat_type(quote!(_world: usize));
    let pat = pat_ident(&arg);
    let pat_span = pat.span();
    let ty: syn::Type = parse_quote!(usize);
    let mut ctx = ClassificationContext::new(&mut extracted, &mut placeholders);
    let handled = match classify_fixture_or_step(&mut ctx, &mut arg, pat, ty) {
        Ok(handled) => handled,
        Err(err) => panic!("classification should succeed: {err}"),
    };

    assert!(handled);
    // Named predicate keeps the `matches!` guard within the two-branch limit.
    let spans_match = |name: &syn::Ident| {
        name.span().start() == pat_span.start() && name.span().end() == pat_span.end()
    };
    assert!(matches!(
        extracted.args.as_slice(),
        [Arg::Fixture { name, .. }]
        if name == &ident("world") && spans_match(name)
    ));
}

#[test]
fn classify_fixture_or_step_keeps_explicit_from_name_exact() {
    let mut extracted = ExtractedArgs::default();
    let mut placeholders = HashSet::new();
    let mut arg: syn::PatType = parse_quote!(state: usize);
    arg.attrs.push(parse_quote!(#[from(_world)]));
    let ty: syn::Type = parse_quote!(usize);
    let mut ctx = ClassificationContext::new(&mut extracted, &mut placeholders);
    let handled = match classify_fixture_or_step(&mut ctx, &mut arg, ident("state"), ty) {
        Ok(handled) => handled,
        Err(err) => panic!("classification should succeed: {err}"),
    };

    assert!(handled, "the argument should classify as a fixture");
    assert!(
        matches!(
            extracted.args.as_slice(),
            [Arg::Fixture { pat, name, .. }]
            if matches!(pat, ParamLabel::Named(label_ident) if label_ident == &ident("state"))
                && name == &ident("_world")
        ),
        "expected one `state` fixture bound to `_world`, got {} arguments",
        extracted.args.len()
    );
}
