//! Unit tests for `#[scenario]` attribute argument parsing.

use proptest::prelude::*;
use quote::quote;
use syn::parse_quote;

use super::{AttributeSelection, ScenarioArgs};

fn parse_scenario_args(tokens: proc_macro2::TokenStream) -> syn::Result<ScenarioArgs> {
    syn::parse2(tokens)
}

fn assert_parse_error_contains(result: syn::Result<ScenarioArgs>, expected_keyword: &str) {
    match result {
        Ok(_) => panic!("parsing should fail"),
        Err(err) => {
            let msg = err.to_string();
            assert!(
                msg.contains(expected_keyword),
                "error should contain '{expected_keyword}': {msg}"
            );
        }
    }
}

#[test]
fn parses_harness_argument() {
    let args = parse_scenario_args(quote!(
        path = "test.feature",
        harness = rstest_bdd_harness::StdHarness
    ))
    .expect("scenario args should parse");
    assert_eq!(args.path.value(), "test.feature");
    let harness = args.harness.expect("harness should be set");
    let harness_str = quote!(#harness).to_string();
    assert!(
        harness_str.contains("StdHarness"),
        "should contain StdHarness: {harness_str}"
    );
}

#[test]
fn parses_attributes_argument() {
    let args = parse_scenario_args(quote!(
        path = "test.feature",
        attributes = rstest_bdd_harness::DefaultAttributePolicy
    ))
    .expect("scenario args should parse");
    let attr_policy = args
        .attributes
        .policy_path()
        .expect("attributes policy should be set");
    let attr_str = quote!(#attr_policy).to_string();
    assert!(
        attr_str.contains("DefaultAttributePolicy"),
        "should contain DefaultAttributePolicy: {attr_str}"
    );
}

#[test]
fn parses_callable_empty_attribute_list() {
    let args = parse_scenario_args(quote!(path = "test.feature", attributes = []))
        .expect("scenario args should parse");
    assert!(
        args.attributes.is_callable(),
        "an empty attribute list must select callable emission"
    );
    assert!(
        args.attributes.policy_path().is_none(),
        "callable emission selects no attribute policy"
    );
}

#[test]
fn rejects_non_empty_attribute_list() {
    let result = parse_scenario_args(quote!(
        path = "test.feature",
        attributes = [rstest_bdd_harness::DefaultAttributePolicy]
    ));
    assert_parse_error_contains(result, "only an empty attribute list");
}

#[test]
fn parses_harness_and_attributes_together() {
    let args = parse_scenario_args(quote!(
        path = "test.feature",
        harness = my::Harness,
        attributes = my::Policy
    ))
    .expect("scenario args should parse");
    assert!(
        args.harness.is_some(),
        "the harness argument must be present"
    );
    assert!(
        args.attributes.policy_path().is_some(),
        "the explicit attribute policy must be present"
    );
}

#[test]
fn parses_harness_with_all_other_arguments() {
    let args = parse_scenario_args(quote!(
        path = "test.feature",
        name = "My scenario",
        tags = "@fast",
        harness = my::Harness,
        attributes = my::Policy
    ))
    .expect("scenario args should parse");
    assert_eq!(args.path.value(), "test.feature");
    assert!(args.selector.is_some());
    assert!(args.tag_filter.is_some());
    assert!(
        args.harness.is_some(),
        "the harness argument must be present"
    );
    assert!(
        args.attributes.policy_path().is_some(),
        "the explicit attribute policy must be present"
    );
}

#[test]
fn defaults_harness_and_attributes_to_absent() {
    let args =
        parse_scenario_args(quote!(path = "test.feature")).expect("scenario args should parse");
    assert!(args.harness.is_none());
    assert!(
        matches!(args.attributes, AttributeSelection::Omitted),
        "an omitted argument must produce `AttributeSelection::Omitted`"
    );
    assert!(
        args.skip_unless.is_none(),
        "skip_unless must default to None when the argument is absent",
    );
}

#[test]
fn parses_skip_unless_precondition() {
    let args = parse_scenario_args(quote!(
        path = "test.feature",
        skip_unless = gates::credentials_available
    ))
    .expect("scenario args should parse");
    let predicate = args.skip_unless.expect("skip_unless should be set");
    assert_eq!(
        quote!(#predicate).to_string(),
        "gates :: credentials_available",
        "the predicate path should survive parsing verbatim",
    );
}

#[test]
fn parses_libraries_in_declaration_order() {
    let args = parse_scenario_args(quote!(
        path = "test.feature",
        libraries = [accounts, filesystem]
    ))
    .expect("scenario args should parse");
    let libraries = args.libraries.expect("libraries should be set");
    let paths: Vec<_> = libraries
        .iter()
        .map(|path| quote!(#path).to_string())
        .collect();
    assert_eq!(paths, ["accounts", "filesystem"]);
}

/// Assert the exact duplicate-argument diagnostic for a parse result.
///
/// `ParseStream::error` prefixes the end-of-input cursor context, so the
/// complete diagnostic is pinned here rather than a substring.
fn assert_duplicate_argument_error(result: syn::Result<ScenarioArgs>, label: &str) {
    let expected = format!("unexpected end of input, duplicate `{label}` argument");
    match result {
        Ok(_) => panic!("parsing should fail"),
        Err(err) => assert_eq!(err.to_string(), expected),
    }
}

#[rstest::rstest]
#[case::path(quote!(path = "a.feature", path = "b.feature"), "path")]
#[case::tags(quote!(path = "a.feature", tags = "@a", tags = "@b"), "tags")]
#[case::harness(
    quote!(path = "a.feature", harness = a::H, harness = b::H),
    "harness"
)]
#[case::libraries(
    quote!(path = "a.feature", libraries = [a], libraries = [b]),
    "libraries"
)]
#[case::skip_unless(
    quote!(path = "a.feature", skip_unless = a::gate, skip_unless = b::gate),
    "skip_unless"
)]
fn rejects_duplicate_arguments_with_exact_messages(
    #[case] tokens: proc_macro2::TokenStream,
    #[case] label: &str,
) {
    assert_duplicate_argument_error(parse_scenario_args(tokens), label);
}

#[test]
fn rejects_duplicate_attributes_on_the_repeated_keyword() {
    // `attributes` carries its own keyword span, so its duplicate diagnostic
    // does not inherit `ParseStream::error`'s end-of-input prefix.
    let result = parse_scenario_args(quote!(
        path = "a.feature",
        attributes = a::P,
        attributes = b::P
    ));
    match result {
        Ok(_) => panic!("duplicate `attributes` must fail"),
        Err(err) => assert_eq!(
            err.to_string(),
            "duplicate `attributes` argument",
            "duplicate attributes must name only the repeated argument"
        ),
    }
}

#[test]
fn rejects_repeated_library_paths() {
    let result = parse_scenario_args(quote!(
        path = "test.feature",
        libraries = [accounts, accounts]
    ));
    assert_parse_error_contains(result, "duplicate step library");
}

#[test]
fn rejects_unknown_argument() {
    let result = parse_scenario_args(quote!(path = "test.feature", unknown = "value"));
    assert!(result.is_err());
}

#[test]
fn global_marker_special_case_is_limited_to_the_runtime_crate() {
    let builtin: syn::Path = parse_quote!(rstest_bdd::global);
    let user_library: syn::Path = parse_quote!(steps::global);

    let builtin_tokens = super::library_marker_path(&builtin).to_string();
    let user_tokens = super::library_marker_path(&user_library).to_string();

    assert!(
        builtin_tokens.contains("global :: STEP_LIBRARY"),
        "{builtin_tokens}"
    );
    assert!(
        !builtin_tokens.contains("__RSTEST_BDD_STEP_LIBRARY_global"),
        "{builtin_tokens}"
    );
    assert!(
        user_tokens.contains("__RSTEST_BDD_STEP_LIBRARY_global"),
        "{user_tokens}"
    );
    assert!(
        !user_tokens.contains("global :: STEP_LIBRARY"),
        "{user_tokens}"
    );
}

#[rstest::rstest]
#[case::name_then_index(
    quote!(path = "a.feature", name = "Example", index = 0),
    "`index` cannot be combined with `name`",
    "`name` cannot be combined with `index`; choose one selector"
)]
#[case::index_then_name(
    quote!(path = "a.feature", index = 0, name = "Example"),
    "`name` cannot be combined with `index`; choose one selector",
    "`index` cannot be combined with `name`"
)]
fn reports_selector_conflicts_with_new_selector_first(
    #[case] tokens: proc_macro2::TokenStream,
    #[case] primary: &str,
    #[case] combined: &str,
) {
    let Err(err) = parse_scenario_args(tokens) else {
        panic!("parsing should fail");
    };
    assert_eq!(err.to_string(), primary);
    let rendered = err.to_compile_error().to_string();
    let Some(primary_at) = rendered.find(primary) else {
        panic!("compiled error should contain the primary message: {rendered}");
    };
    let Some(combined_at) = rendered.find(combined) else {
        panic!("compiled error should contain the combined message: {rendered}");
    };
    assert!(
        primary_at < combined_at,
        "primary diagnostic should precede the combined one: {rendered}"
    );
}

proptest! {
    #[test]
    fn attribute_list_contract_holds_for_generated_paths(
        paths in prop::collection::vec(
            "[a-z][a-z0-9_]{0,8}(::[A-Z][A-Za-z0-9_]{0,8}){0,2}",
            0..4,
        ),
    ) {
        let source = format!(
            "path = \"test.feature\", attributes = [{}]",
            paths.join(", ")
        );
        let parsed = syn::parse_str::<ScenarioArgs>(&source);
        if paths.is_empty() {
            let args = parsed.expect("the empty attribute list should select callable emission");
            prop_assert!(
                args.attributes.is_callable(),
                "an empty attribute list must select callable emission: {source}"
            );
            prop_assert!(
                args.attributes.policy_path().is_none(),
                "callable emission must not select a policy path: {source}"
            );
        } else {
            let Err(error) = parsed else {
                panic!("a non-empty attribute list must be rejected: {source}");
            };
            prop_assert!(
                error.to_string().contains("only an empty attribute list"),
                "the error must name the empty-list rule for {source}: {error}"
            );
        }
    }
}
