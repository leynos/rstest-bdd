//! Malformed and conflicting argument classification tests.

use super::*;

#[rstest]
// Both the last-wins (`#[from(a)] #[from(b)]`) and the silently-stripped
// bare-duplicate forms must fail.
#[case::duplicate_from_named(
    quote!(#[from(a)] #[from(b)] u: String),
    "u",
    quote!(String),
    "duplicate `#[from]` attribute"
)]
#[case::duplicate_from_bare(
    quote!(#[from] #[from] u: String),
    "u",
    quote!(String),
    "duplicate `#[from]` attribute"
)]
#[case::name_value_from(
    quote!(#[from = "db"] pool: String),
    "pool",
    quote!(String),
    "expects an identifier or no arguments"
)]
// A duplicate is reported even when the second attribute is malformed: the
// scanner stops parsing payloads once any error (malformed or duplicate) is
// seen, so the duplicate takes precedence.
#[case::duplicate_before_malformed(
    quote!(#[from(a)] #[from = "db"] u: String),
    "u",
    quote!(String),
    "duplicate `#[from]` attribute"
)]
// `_1` normalizes to `1`, which is not a valid identifier; the classifier must
// reject it rather than emit a broken fixture name.
#[case::invalid_normalized_name(
    quote!(_1: usize),
    "_1",
    quote!(usize),
    "is not a valid identifier"
)]
fn classify_fixture_or_step_rejects_malformed_parameters(
    #[case] arg_tokens: TokenStream2,
    #[case] pat_name: &str,
    #[case] ty_tokens: TokenStream2,
    #[case] expected_fragment: &str,
) {
    let err = classification_error(ExtractedArgs::default(), arg_tokens, pat_name, ty_tokens);
    assert!(
        err.contains(expected_fragment),
        "expected {expected_fragment:?} in error, got {err:?}"
    );
}

#[rstest]
#[case::exact_name("blocked")]
// `_blocked` normalizes to `blocked`, which the `#[step_args]` struct owns.
// The guard must compare the normalized name, or the leading underscore would
// let the parameter shadow the struct field unnoticed.
#[case::underscore_normalized("_blocked")]
fn classify_fixture_or_step_respects_blocked_placeholders(
    step_struct_extracted: ExtractedArgs,
    #[case] pat_name: &str,
) {
    let arg_tokens: TokenStream2 = match format!("{pat_name}: String").parse() {
        Ok(tokens) => tokens,
        Err(err) => panic!("failed to parse argument tokens: {err}"),
    };
    let err = classification_error(step_struct_extracted, arg_tokens, pat_name, quote!(String));
    assert!(
        err.contains("#[step_args] cannot be combined with named step arguments"),
        "expected the step_args conflict diagnostic, got {err:?}"
    );
}

#[test]
fn classify_fixture_or_step_strips_from_attribute_on_success() {
    let mut extracted = ExtractedArgs::default();
    let mut placeholders = HashSet::new();
    let mut arg = pat_type(quote!(#[from(db)] pool: DbPool));
    let pat = ident("pool");
    let ty: syn::Type = parse_quote!(DbPool);
    let mut ctx = ClassificationContext::new(&mut extracted, &mut placeholders);
    if let Err(err) = classify_fixture_or_step(&mut ctx, &mut arg, pat, ty) {
        panic!("classification should succeed: {err}");
    }

    // The `#[from]` attribute must be stripped so the generated wrapper does
    // not re-emit it, and the explicit name overrides the parameter identifier.
    assert!(
        arg.attrs.is_empty(),
        "#[from] should be stripped on success"
    );
    let name = ident("db");
    assert!(matches!(
        extracted.args.as_slice(),
        [Arg::Fixture { name: fixture_name, .. }] if fixture_name == &name
    ));
}
