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

/// Classify `arg_tokens` as a `#[docstring]` parameter and return either the
/// binding or the rejection message.
fn classify_docstring_binding_result(
    arg_tokens: TokenStream2,
    pat_name: &str,
    placeholders: &[&str],
) -> Result<Option<DocStringBinding>, String> {
    let mut extracted = ExtractedArgs::default();
    let placeholders: HashSet<String> =
        placeholders.iter().map(|name| (*name).to_owned()).collect();
    let mut arg = pat_type(arg_tokens);
    let pat = ident(pat_name);
    let handled = classify_docstring_binding(&mut extracted, &mut arg, &pat, &placeholders)
        .map_err(|error| error.to_string())?;
    if !handled {
        return Ok(None);
    }
    match extracted.args.last() {
        Some(Arg::DocString { binding, .. }) => Ok(Some(binding.clone())),
        _ => Err("classification pushed no DocString argument".to_owned()),
    }
}

#[rstest]
#[case::with_datatable(
    quote!(#[docstring] #[datatable] document: DocString),
    "`#[docstring]` cannot be combined with `#[datatable]`"
)]
#[case::duplicate_marker(
    quote!(#[docstring] #[docstring] document: DocString),
    "duplicate `#[docstring]` attribute"
)]
#[case::unknown_key(
    quote!(#[docstring(format = decode)] document: String),
    "`#[docstring(...)]` accepts only `with = <callable>`"
)]
#[case::name_value_form(
    quote!(#[docstring = "json"] document: String),
    "`#[docstring]` takes either no arguments or `with = <callable>`"
)]
#[case::empty_list(
    quote!(#[docstring()] document: String),
    "`#[docstring()]` requires `with = <callable>`"
)]
fn docstring_marker_rejects_malformed_or_conflicting_forms(
    #[case] arg_tokens: TokenStream2,
    #[case] expected_fragment: &str,
) {
    let err = classify_docstring_binding_result(arg_tokens, "document", &[])
        .expect_err("the marker must be rejected");
    assert!(
        err.contains(expected_fragment),
        "expected {expected_fragment:?} in error, got {err:?}"
    );
}

#[test]
fn docstring_marker_rejects_placeholder_name_conflict() {
    let err = classify_docstring_binding_result(
        quote!(#[docstring] count: DocString),
        "count",
        &["count"],
    )
    .expect_err("a placeholder-bound name must be rejected");
    assert!(
        err.contains("`#[docstring]` parameter `count` conflicts with a step placeholder"),
        "expected the placeholder conflict diagnostic, got {err:?}"
    );
}

#[test]
fn docstring_marker_rejects_a_placeholder_owned_by_step_args() {
    let mut extracted = ExtractedArgs::default();
    extracted.blocked_placeholders.insert("count".to_owned());
    let mut arg = pat_type(quote!(#[docstring] count: DocString));
    let pat = ident("count");
    let placeholders = HashSet::new();
    let err = classify_docstring_binding(&mut extracted, &mut arg, &pat, &placeholders)
        .expect_err("a placeholder owned by #[step_args] must be rejected");
    assert!(
        err.to_string()
            .contains("`#[docstring]` parameter `count` conflicts with a step placeholder"),
        "expected the blocked placeholder conflict diagnostic, got {err}"
    );
}

#[test]
fn docstring_marker_accepts_bare_and_with_forms() {
    let bare = classify_docstring_binding_result(
        quote!(#[docstring] document: DocString),
        "document",
        &[],
    )
    .expect("a bare marker must classify")
    .expect("the marker must yield a binding");
    assert_eq!(
        bare,
        DocStringBinding::Owned,
        "a bare marker binds an owned DocString"
    );

    let decoded = classify_docstring_binding_result(
        quote!(#[docstring(with = decode)] value: Payload),
        "value",
        &[],
    )
    .expect("a with-form marker must classify")
    .expect("the marker must yield a binding");
    assert!(
        matches!(decoded, DocStringBinding::Decoded { .. }),
        "a with-form marker must bind through the decoder, got {decoded:?}"
    );
}
