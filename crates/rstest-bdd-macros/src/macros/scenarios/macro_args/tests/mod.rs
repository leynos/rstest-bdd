//! Unit tests for `scenarios!` macro argument parsing.

use quote::quote;
use syn::parse_quote;

use super::{
    FixtureSpec,
    RuntimeCompatibilityAlias,
    RuntimeMode,
    ScenariosArgs,
    TestAttributeHint,
    runtime_compatibility_alias,
};

fn try_parse_scenarios_args(tokens: proc_macro2::TokenStream) -> syn::Result<ScenariosArgs> {
    syn::parse2(tokens)
}

/// Parse `scenarios!` arguments, panicking on failure.
///
/// A macro rather than a helper function so that panic line numbers point at
/// the calling test.
macro_rules! parse_scenarios_args {
    ($tokens:expr) => {{
        match try_parse_scenarios_args($tokens) {
            Ok(args) => args,
            Err(err) => panic!("scenarios args should parse: {err}"),
        }
    }};
}

fn parse_fixture_spec(tokens: proc_macro2::TokenStream) -> syn::Result<FixtureSpec> {
    syn::parse2(tokens)
}
fn type_to_string(ty: &syn::Type) -> String { quote!(#ty).to_string() }

// Centralizes error-message checking so individual rejection tests stay one-liners.
fn assert_parse_error_contains(result: syn::Result<ScenariosArgs>, expected_keyword: &str) {
    match result {
        Ok(_) => panic!("parsing should fail"),
        Err(err) => {
            let msg = err.to_string();
            assert!(
                msg.contains(expected_keyword),
                "error message should contain '{expected_keyword}': {msg}"
            );
        }
    }
}

// Pins the full duplicate-argument diagnostic rather than a substring.
// `ParseStream::error` prefixes the end-of-input cursor context.
fn assert_duplicate_argument_error(result: syn::Result<ScenariosArgs>, label: &str) {
    let expected = format!("unexpected end of input, duplicate `{label}` argument");
    match result {
        Ok(_) => panic!("parsing should fail"),
        Err(err) => assert_eq!(err.to_string(), expected),
    }
}

// Keeps fixture-rejection tests concise by hiding the parse-and-check boilerplate.
fn assert_fixture_parse_fails(tokens: proc_macro2::TokenStream) {
    assert!(parse_fixture_spec(tokens).is_err(), "parsing should fail");
}
// Unwraps the optional tag filter so callers don't repeat the Option dance.
// A macro rather than a helper function so that panic line numbers point at
// the calling test.
macro_rules! assert_tag_filter_eq {
    ($args:expr, $expected:expr) => {{
        let Some(tag_filter) = $args.tag_filter.as_ref() else {
            panic!("tag_filter should be set");
        };
        assert_eq!(tag_filter.value(), $expected);
    }};
}

mod combined_arguments;
mod library_markers;

#[test]
fn fixture_spec_parses_simple_type() {
    let spec: FixtureSpec =
        parse_fixture_spec(parse_quote!(world: TestWorld)).expect("fixture spec should parse");
    assert_eq!(spec.name.to_string(), "world");
    assert!(type_to_string(&spec.ty).contains("TestWorld"));
}

#[test]
fn fixture_spec_parses_generic_type() {
    let spec: FixtureSpec = parse_fixture_spec(parse_quote!(counter: RefCell<CounterWorld>))
        .expect("fixture spec should parse");
    assert_eq!(spec.name.to_string(), "counter");
    let ty_str = type_to_string(&spec.ty);
    assert!(ty_str.contains("RefCell"));
    assert!(ty_str.contains("CounterWorld"));
}

#[test]
fn fixture_spec_parses_path_type() {
    let spec: FixtureSpec = parse_fixture_spec(parse_quote!(db: std::sync::Arc<Database>))
        .expect("fixture spec should parse");
    assert_eq!(spec.name.to_string(), "db");
}

#[test]
fn fixture_spec_rejects_missing_colon() {
    assert_fixture_parse_fails(parse_quote!(world TestWorld));
}

#[test]
fn fixture_spec_rejects_missing_type() { assert_fixture_parse_fails(parse_quote!(world:)); }
#[test]
fn scenarios_args_parses_positional_dir() {
    let args: ScenariosArgs = parse_scenarios_args!(parse_quote!("tests/features"));
    assert_eq!(args.dir.value(), "tests/features");
    assert!(args.tag_filter.is_none());
    assert!(args.fixtures.is_empty());
}

#[test]
fn scenarios_args_parses_named_dir() {
    let args: ScenariosArgs = parse_scenarios_args!(parse_quote!(dir = "tests/features"));
    assert_eq!(args.dir.value(), "tests/features");
}

#[test]
fn scenarios_args_parses_named_path() {
    let args: ScenariosArgs = parse_scenarios_args!(parse_quote!(path = "tests/features"));
    assert_eq!(args.dir.value(), "tests/features");
}

#[test]
fn scenarios_args_parses_with_tags() {
    let args: ScenariosArgs = parse_scenarios_args!(parse_quote!("tests/features", tags = "@fast"));
    assert_eq!(args.dir.value(), "tests/features");
    assert_tag_filter_eq!(&args, "@fast");
}

#[test]
fn scenarios_args_parses_single_fixture() {
    let args: ScenariosArgs =
        parse_scenarios_args!(parse_quote!("tests/features", fixtures = [world: TestWorld]));
    assert_eq!(args.fixtures.len(), 1);
    assert_eq!(
        args.fixtures
            .first()
            .expect("first fixture")
            .name
            .to_string(),
        "world"
    );
}

#[test]
fn scenarios_args_parses_multiple_fixtures() {
    let args: ScenariosArgs = parse_scenarios_args!(parse_quote!(
        "tests/features",
        fixtures = [world: TestWorld, db: Database]
    ));
    assert_eq!(args.fixtures.len(), 2);
    assert_eq!(
        args.fixtures
            .first()
            .expect("first fixture")
            .name
            .to_string(),
        "world"
    );
    assert_eq!(
        args.fixtures
            .get(1)
            .expect("second fixture")
            .name
            .to_string(),
        "db"
    );
}

#[test]
fn scenarios_args_rejects_missing_dir() {
    let result = try_parse_scenarios_args(parse_quote!(tags = "@fast"));
    assert_parse_error_contains(result, "dir");
}

#[rstest::rstest]
#[case::dir(quote!(dir = "a", path = "b"), "dir/path")]
#[case::tags(quote!("tests/features", tags = "@a", tags = "@b"), "tags")]
#[case::fixtures(
    quote!("tests/features", fixtures = [a: A], fixtures = [b: B]),
    "fixtures"
)]
#[case::runtime(
    quote!(
        "tests/features",
        runtime = "tokio-current-thread",
        runtime = "tokio-current-thread"
    ),
    "runtime"
)]
#[case::harness(quote!("tests/features", harness = a::H, harness = b::H), "harness")]
#[case::attributes(
    quote!("tests/features", attributes = a::P, attributes = b::P),
    "attributes"
)]
#[case::libraries(
    quote!("tests/features", libraries = [a], libraries = [b]),
    "libraries"
)]
fn scenarios_args_rejects_duplicate_arguments_with_exact_messages(
    #[case] tokens: proc_macro2::TokenStream,
    #[case] label: &str,
) {
    assert_duplicate_argument_error(try_parse_scenarios_args(tokens), label);
}

#[test]
fn scenarios_args_rejects_unknown_argument() {
    let result = try_parse_scenarios_args(parse_quote!("tests/features", unknown = "value"));
    assert!(result.is_err());
}

#[test]
fn scenarios_args_rejects_callable_attribute_list() {
    // Only `#[scenario]` accepts `attributes = []`; `scenarios!` parses the
    // argument as a policy path and rejects the list at its keyword.
    let result = try_parse_scenarios_args(quote!("tests/features", attributes = []));
    match result {
        Ok(_) => panic!("`scenarios!` must reject `attributes = []`"),
        Err(err) => assert_eq!(
            err.to_string(),
            concat!(
                "`scenarios!` does not accept an attribute list; ",
                "callable emission (`attributes = []`) is only available on `#[scenario]`"
            ),
            "the diagnostic must name the rejected list and the macro that supports it"
        ),
    }
}

#[test]
fn scenarios_args_parses_empty_fixtures() {
    let args: ScenariosArgs = parse_scenarios_args!(parse_quote!("tests/features", fixtures = []));
    assert!(args.fixtures.is_empty());
}

#[test]
fn scenarios_args_parses_fixtures_with_trailing_comma() {
    let args: ScenariosArgs = parse_scenarios_args!(parse_quote!(
        "tests/features",
        fixtures = [world: TestWorld,]
    ));
    assert_eq!(args.fixtures.len(), 1);
}

#[test]
fn scenarios_args_defaults_to_sync_runtime() {
    let args: ScenariosArgs = parse_scenarios_args!(parse_quote!("tests/features"));
    assert_eq!(args.runtime, RuntimeMode::Sync);
    assert_eq!(runtime_compatibility_alias(args.runtime), None);
    assert!(!args.runtime.is_async());
}

#[test]
fn scenarios_args_parses_runtime_tokio_current_thread() {
    let args: ScenariosArgs = parse_scenarios_args!(parse_quote!(
        "tests/features",
        runtime = "tokio-current-thread"
    ));
    assert_eq!(args.runtime, RuntimeMode::TokioCurrentThread);
    assert_eq!(
        runtime_compatibility_alias(args.runtime),
        Some(RuntimeCompatibilityAlias::TokioHarnessAdapter)
    );
    assert!(args.runtime.is_async());
}

#[test]
fn scenarios_args_rejects_unknown_runtime() {
    let result =
        try_parse_scenarios_args(parse_quote!("tests/features", runtime = "unknown-runtime"));
    assert_parse_error_contains(result, "unknown runtime");
}

#[rstest::rstest]
#[case::sync(RuntimeMode::Sync, TestAttributeHint::RstestOnly)]
#[case::tokio(
    RuntimeMode::TokioCurrentThread,
    TestAttributeHint::RstestWithTokioCurrentThread
)]
fn runtime_mode_returns_expected_hint(
    #[case] mode: RuntimeMode,
    #[case] expected: TestAttributeHint,
) {
    assert_eq!(mode.test_attribute_hint(), expected);
}

#[test]
fn runtime_mode_is_imported_from_policy_crate() {
    let policy_mode: rstest_bdd_policy::RuntimeMode = RuntimeMode::TokioCurrentThread;
    let macro_mode: RuntimeMode = rstest_bdd_policy::RuntimeMode::Sync;

    assert_eq!(policy_mode, RuntimeMode::TokioCurrentThread);
    assert_eq!(macro_mode, RuntimeMode::Sync);
}

#[test]
fn test_attribute_hint_is_imported_from_policy_crate() {
    let policy_hint: rstest_bdd_policy::TestAttributeHint = TestAttributeHint::RstestOnly;
    let macro_hint: TestAttributeHint =
        rstest_bdd_policy::TestAttributeHint::RstestWithTokioCurrentThread;

    assert_eq!(policy_hint, TestAttributeHint::RstestOnly);
    assert_eq!(macro_hint, TestAttributeHint::RstestWithTokioCurrentThread);
}

fn assert_extension_param_body(args: &ScenariosArgs, expected_fragment: &str, is_harness: bool) {
    let (rendered, other_is_none) = if is_harness {
        let (Some(h), other) = (args.harness.as_ref(), args.attributes.is_none()) else {
            panic!("harness should be set");
        };
        (quote!(#h).to_string(), other)
    } else {
        let (Some(a), other) = (args.attributes.as_ref(), args.harness.is_none()) else {
            panic!("attributes should be set");
        };
        (quote!(#a).to_string(), other)
    };
    assert!(
        rendered.contains(expected_fragment),
        "should contain {expected_fragment}: {rendered}"
    );
    assert!(other_is_none, "the other field should be None");
}

#[rstest::rstest]
#[case::harness(
    parse_quote!("tests/features", harness = rstest_bdd_harness::StdHarness),
    "StdHarness",
    true,
)]
#[case::attributes(
    parse_quote!("tests/features", attributes = rstest_bdd_harness::DefaultAttributePolicy),
    "DefaultAttributePolicy",
    false,
)]
fn scenarios_args_parses_single_extension_param(
    #[case] tokens: proc_macro2::TokenStream,
    #[case] expected_fragment: &str,
    #[case] is_harness: bool,
) {
    let args: ScenariosArgs = parse_scenarios_args!(tokens);
    assert_eq!(args.dir.value(), "tests/features");
    assert_extension_param_body(&args, expected_fragment, is_harness);
}

#[test]
fn scenarios_args_parses_harness_and_attributes_together() {
    let args: ScenariosArgs = parse_scenarios_args!(parse_quote!(
        "tests/features",
        harness = my::Harness,
        attributes = my::Policy
    ));
    assert!(args.harness.is_some());
    assert!(args.attributes.is_some());
}

#[test]
fn scenarios_args_defaults_harness_and_attributes_to_none() {
    let args: ScenariosArgs = parse_scenarios_args!(parse_quote!("tests/features"));
    assert!(args.harness.is_none());
    assert!(args.attributes.is_none());
}

#[test]
fn scenarios_args_rejects_repeated_library_paths() {
    let result =
        try_parse_scenarios_args(quote!(dir = "features", libraries = [accounts, accounts]));
    assert_parse_error_contains(result, "duplicate step library");
}
