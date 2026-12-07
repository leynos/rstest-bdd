//! Step parsing code generation tests.

use super::*;

#[test]
fn gen_step_parses_uses_direct_assignment_for_str_reference() {
    let code = generate_step_parse_for_single_arg(parse_quote!(&str));

    assert!(
        !code.contains("parse"),
        "&str should not use parse(): {code}"
    );
    // Use whitespace-normalized comparison to avoid fragility from token stream formatting
    let normalized = code.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        normalized.contains("__raw0 : & str"),
        "should have typed raw variable: {code}"
    );
}

#[test]
fn gen_step_parses_uses_parse_for_owned_string() {
    let code = generate_step_parse_for_single_arg(parse_quote!(String));

    assert!(code.contains("parse"), "String should use parse(): {code}");
}

#[test]
fn gen_step_parses_handles_mixed_str_and_parsed_types() {
    let pattern: syn::LitStr = parse_quote!("test {tag} {count}");
    let ident: syn::Ident = parse_quote!(test_step);
    let meta = sample_meta(&pattern, &ident);

    let str_arg = Arg::Step {
        pat: parse_quote!(tag),
        ty: parse_quote!(&str),
    };
    let usize_arg = Arg::Step {
        pat: parse_quote!(count),
        ty: parse_quote!(usize),
    };
    let bindings = build_bindings(2);
    let args = bind_args(&[&str_arg, &usize_arg], &bindings);
    let captures = vec![
        quote! { captures.get(0).map(|m| m.as_str()) },
        quote! { captures.get(1).map(|m| m.as_str()) },
    ];

    let hints: Vec<Option<String>> = vec![None, None];
    let tokens = gen_step_parses(&args, &captures, &hints, meta);

    assert_eq!(tokens.len(), 2, "expected two token streams");
    #[expect(clippy::indexing_slicing, reason = "length verified above")]
    let str_code = tokens[0].to_string();
    assert!(
        !str_code.contains("parse"),
        "&str should not use parse(): {str_code}"
    );

    #[expect(clippy::indexing_slicing, reason = "length verified above")]
    let usize_code = tokens[1].to_string();
    assert!(
        usize_code.contains("parse"),
        "usize should use parse(): {usize_code}"
    );
}

#[rstest]
#[case(parse_quote!(&str), false, "&str with :string hint should not use parse()")]
#[case(parse_quote!(String), true, "String with :string hint should use parse()")]
fn gen_step_parses_strips_quotes_for_string_hint(
    #[case] ty: syn::Type,
    #[case] should_parse: bool,
    #[case] parse_description: &str,
) {
    let code = generate_step_parse_with_hint(ty, Some("string".to_owned()));

    // Should contain quote stripping code
    assert!(
        code.contains("__raw0 . len () - 1"),
        "should strip quotes: {code}"
    );

    // Conditionally assert parse() presence based on type
    if should_parse {
        assert!(code.contains("parse"), "{parse_description}: {code}");
    } else {
        assert!(!code.contains("parse"), "{parse_description}: {code}");
    }
}

#[test]
fn gen_step_parses_no_quote_strip_without_string_hint() {
    let code = generate_step_parse_for_single_arg(parse_quote!(String));

    // Should NOT contain quote stripping code
    assert!(
        !code.contains("len () - 1"),
        "should not strip quotes without hint: {code}"
    );
}

#[test]
fn gen_step_parses_applies_hints_only_to_matching_arguments() {
    let pattern: syn::LitStr = parse_quote!("test {name} {count}");
    let ident: syn::Ident = parse_quote!(test_step);
    let meta = sample_meta(&pattern, &ident);

    let name_arg = Arg::Step {
        pat: parse_quote!(name),
        ty: parse_quote!(&str),
    };
    let count_arg = Arg::Step {
        pat: parse_quote!(count),
        ty: parse_quote!(usize),
    };
    let bindings = build_bindings(2);
    let args = bind_args(&[&name_arg, &count_arg], &bindings);
    let captures = vec![
        quote! { captures.get(0).map(|m| m.as_str()) },
        quote! { captures.get(1).map(|m| m.as_str()) },
    ];

    // Only first argument has :string hint
    let hints: Vec<Option<String>> = vec![Some("string".to_owned()), None];
    let tokens = gen_step_parses(&args, &captures, &hints, meta);

    assert_eq!(tokens.len(), 2, "expected two token streams");

    // First argument (with :string hint) should have quote stripping
    #[expect(clippy::indexing_slicing, reason = "length verified above")]
    let name_code = tokens[0].to_string();
    assert!(
        name_code.contains("__raw0 . len () - 1"),
        "first arg with :string hint should strip quotes: {name_code}"
    );
    assert!(
        !name_code.contains("parse"),
        "&str should not use parse(): {name_code}"
    );

    // Second argument (without hint) should NOT have quote stripping
    #[expect(clippy::indexing_slicing, reason = "length verified above")]
    let count_code = tokens[1].to_string();
    assert!(
        !count_code.contains("len () - 1"),
        "second arg without :string hint should not strip quotes: {count_code}"
    );
    assert!(
        count_code.contains("parse"),
        "usize should use parse(): {count_code}"
    );
}

#[test]
fn gen_step_parses_string_hint_includes_parse_error_message() {
    // When :string hint is used with an owned type, the error message should still
    // reference the original type and pattern for debugging purposes
    let code = generate_step_parse_with_hint(parse_quote!(String), Some("string".to_owned()));

    // Should contain error message with type information
    assert!(
        code.contains("failed to parse argument"),
        "should include parse error message: {code}"
    );
    assert!(
        code.contains("stringify ! (name)"),
        "error should reference argument name: {code}"
    );
    assert!(
        code.contains("stringify ! (String)"),
        "error should reference type: {code}"
    );
}

#[rstest]
#[case("u32", "u32 hint should use standard parse path")]
#[case("i64", "i64 hint should use standard parse path")]
#[case("f64", "f64 hint should use standard parse path")]
#[case("unknown", "unknown hint should use standard parse path")]
fn gen_step_parses_non_string_hints_use_standard_parse_path(
    #[case] hint: &str,
    #[case] description: &str,
) {
    let code = generate_step_parse_with_hint(parse_quote!(i32), Some(hint.to_owned()));

    // Non-:string hints should NOT strip quotes
    assert!(
        !code.contains("len () - 1"),
        "{description} - should not strip quotes: {code}"
    );
    // Should use standard parse path
    assert!(
        code.contains("parse"),
        "{description} - should use parse(): {code}"
    );
}
