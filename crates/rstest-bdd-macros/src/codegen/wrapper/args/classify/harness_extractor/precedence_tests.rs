//! The D15 precedence contract, row by row.
//!
//! The extractor stage runs before `#[step_args]` and before the placeholder
//! short-circuit, gated on the extractor shape and the absence of an opt-out.
//! These rows pin that ordering so a mutation that moves the stage cannot pass.

use std::collections::HashSet;

use rstest::rstest;
use syn::parse_quote;

use super::{
    super::super::{Arg, ExtractedArgs, extract_args, harness_borrow::HarnessAccess},
    HarnessForm,
    HarnessRequest,
    ParamLabel,
    tests::extract,
};

/// Classify a step and return its error message.
fn extract_error(source: &str, placeholders: &[&str]) -> String {
    let mut func: syn::ItemFn = match syn::parse_str(source) {
        Ok(func) => func,
        Err(err) => panic!("test source should parse as a function: {err}"),
    };
    let mut placeholders: HashSet<String> =
        placeholders.iter().map(|name| (*name).to_owned()).collect();
    let err: syn::Error = match extract_args(&mut func, &mut placeholders) {
        Ok(_) => panic!("classification should fail for {source}"),
        Err(err) => err,
    };
    err.to_string()
}

/// The single fixture argument.
fn only_fixture(args: &ExtractedArgs) -> (&ParamLabel, &syn::Ident, Option<&HarnessRequest>) {
    let [arg] = args.args.as_slice() else {
        panic!("expected exactly one argument, got {}", args.args.len());
    };
    match arg {
        Arg::Fixture {
            pat, name, harness, ..
        } => (pat, name, harness.as_ref()),
        other => panic!("expected a fixture, got {other:?}"),
    }
}

#[rstest]
#[case("fn s(#[step_args] cx: Harness<Ctx>) {}", "#[step_args]")]
#[case("fn s(#[harness_context] cx: Harness<Ctx>) {}", "#[harness_context]")]
#[case(
    "fn s(cx: Harness<Ctx>, #[harness_context] other: Harness<Ctx>) {}",
    "#[harness_context]"
)]
#[case("fn s(#[datatable] cx: Harness<Ctx>) {}", "#[datatable]")]
#[case(
    "fn s(#[from(rstest_bdd_harness_context)] cx: Harness<Ctx>) {}",
    "#[from(rstest_bdd_harness_context)]"
)]
#[case(
    "fn s(#[harness_context] cx: app::Harness<u32>) {}",
    "#[harness_context]"
)]
#[case(
    "fn s(#[from(rstest_bdd_harness_context)] cx: app::Harness<u32>) {}",
    "#[from(rstest_bdd_harness_context)]"
)]
fn extractor_stage_owns_the_combination(#[case] source: &str, #[case] expected_attribute: &str) {
    let message = extract_error(source, &[]);

    assert!(
        message.contains(expected_attribute),
        "the diagnostic should name {expected_attribute}: {message}"
    );
    assert!(
        message.contains("cannot be combined"),
        "the diagnostic should refuse the combination: {message}"
    );
}

#[rstest]
#[case("#[harness_context] #[from(rstest_bdd_harness_context)] cx: Harness<Ctx>")]
#[case("#[from(rstest_bdd_harness_context)] #[harness_context] cx: Harness<Ctx>")]
fn attribute_order_does_not_change_ownership(#[case] parameter: &str) {
    let source = format!("fn s({parameter}) {{}}");

    let message = extract_error(&source, &[]);

    assert!(
        message.contains("cannot be combined"),
        "either order is refused by one owner: {message}"
    );
}

#[rstest]
#[case("datatable")]
#[case("docstring")]
fn reserved_names_are_refused_before_the_characteristic_classifiers(#[case] name: &str) {
    let source = format!("fn s({name}: Harness<Ctx>) {{}}");

    let message = extract_error(&source, &[]);

    assert!(
        message.contains("reserved") && message.contains(name),
        "the extractor diagnostic should win for a reserved name: {message}"
    );
}

#[test]
fn extractor_named_after_a_marker_placeholder_is_refused() {
    let source = "fn s(_value: Harness<Ctx>) {}";

    let message = extract_error(source, &["value"]);

    assert!(
        message.contains("placeholder") && message.contains("_value"),
        "normalization applies to the placeholder check: {message}"
    );
}

#[rstest]
#[case("#[from(fixture_name)] fixture_name: Harness<Ctx>", "fixture_name")]
#[case("#[from] cx: Harness<Ctx>", "cx")]
fn opt_outs_reach_the_terminal_classifier_unchanged(
    #[case] parameter: &str,
    #[case] expected_name: &str,
) {
    let source = format!("fn s({parameter}) {{}}");

    let args = extract(&source, &[]);
    let (label, name, harness) = only_fixture(&args);

    assert!(
        matches!(label, ParamLabel::Named(ident) if ident == expected_name),
        "the terminal classifier keeps the parameter's own name"
    );
    assert_eq!(name, expected_name, "the opt-out keeps the fixture key");
    assert!(harness.is_none(), "an opt-out records no harness request");
}

#[test]
fn parameter_named_for_the_reserved_key_is_an_extractor() {
    let source = "fn s(rstest_bdd_harness_context: Harness<Ctx>) {}";

    let args = extract(source, &[]);
    let (_, name, harness) = only_fixture(&args);

    assert_eq!(
        name, "rstest_bdd_harness_context",
        "the extractor requests the reserved key"
    );
    let request = harness.expect("the parameter is an extractor");
    assert_eq!(request.access, HarnessAccess::Shared, "shared view");
    assert!(
        matches!(request.form, HarnessForm::Extractor { .. }),
        "the form is an extractor, whatever the name"
    );
}

#[test]
fn legacy_reserved_key_spelling_still_records_a_reference_request() {
    let source = "fn s(#[from(rstest_bdd_harness_context)] cx: &Ctx) {}";

    let args = extract(source, &[]);
    let (_, name, harness) = only_fixture(&args);

    assert_eq!(
        name, "rstest_bdd_harness_context",
        "the legacy spelling keeps the reserved key"
    );
    let request = harness.expect("the legacy spelling records a request");
    assert_eq!(request.access, HarnessAccess::Shared, "a shared reference");
    assert!(
        matches!(request.form, HarnessForm::Reference),
        "the legacy spelling keeps its reference form"
    );
}

#[test]
fn marker_classifier_rejection_is_unchanged_for_an_opt_out_combination() {
    let source = "fn s(#[harness_context] #[from(other)] cx: &Ctx) {}";

    let message = extract_error(source, &[]);

    assert!(
        message.contains("`#[harness_context]` cannot be combined with `#[from]`"),
        "the marker classifier keeps its own diagnostic: {message}"
    );
}

#[test]
fn step_args_still_classifies_a_non_extractor_owned_type() {
    let mut func: syn::ItemFn = parse_quote!(
        fn s(#[step_args] args: Args) {}
    );
    // A step-args struct must have at least one placeholder to populate.
    let mut placeholders = HashSet::from(["value".to_owned()]);
    let args: ExtractedArgs = match extract_args(&mut func, &mut placeholders) {
        Ok(args) => args,
        Err(err) => panic!("step-struct classification should be unchanged: {err}"),
    };

    assert!(
        matches!(args.args.as_slice(), [Arg::StepStruct { .. }]),
        "a non-extractor owned type still reaches the step-struct classifier"
    );
}

#[test]
fn several_wildcard_extractors_keep_distinct_labels() {
    let source = "fn s(_: Harness<Ctx>, _: Harness<Ctx>) {}";
    let args = extract(source, &[]);

    let labels: Vec<_> = args
        .args
        .iter()
        .map(|arg| match arg {
            Arg::Fixture { pat, .. } => pat.clone(),
            other => panic!("expected a fixture, got {other:?}"),
        })
        .collect();
    assert_eq!(labels.len(), 2, "both wildcards are classified");
    assert!(
        matches!(
            labels.first(),
            Some(ParamLabel::Wildcard { position: 1, .. })
        ),
        "the first wildcard is parameter 1"
    );
    assert!(
        matches!(
            labels.get(1),
            Some(ParamLabel::Wildcard { position: 2, .. })
        ),
        "the second wildcard is parameter 2"
    );
}

#[test]
fn two_shared_extractors_are_compatible() {
    let source = "fn s(first: Harness<Ctx>, second: Harness<Ctx>) {}";

    let args = extract(source, &[]);

    assert_eq!(args.args.len(), 2, "both extractors are classified");
}

#[rstest]
#[case("fn s(first: HarnessMut<Ctx>, second: Harness<Ctx>) {}", "second")]
#[case("fn s(first: Harness<Ctx>, second: HarnessMut<Ctx>) {}", "second")]
#[case("fn s(first: HarnessMut<Ctx>, second: HarnessMut<Ctx>) {}", "second")]
fn conflicting_harness_borrows_are_refused(#[case] source: &str, #[case] expected: &str) {
    let message = extract_error(source, &[]);

    assert!(
        message.contains("conflicting harness-context borrows"),
        "the conflict diagnostic is named: {message}"
    );
    assert!(
        message.contains(expected),
        "the diagnostic names the conflicting parameter: {message}"
    );
}

#[test]
fn conflict_message_names_both_written_types_and_access_modes() {
    let message = extract_error("fn s(first: HarnessMut<Ctx>, second: Harness<Ctx>) {}", &[]);

    // Each fragment below is produced by a distinct helper, so the row fails
    // if the diagnostic drops the requested type, the earlier type, or either
    // access word.
    for needle in [
        "`second` borrows the harness context shared",
        "Harness < '_ , Ctx >",
        "while `first` already borrows it exclusively",
        "HarnessMut < '_ , Ctx >",
    ] {
        assert!(
            message.contains(needle),
            "the diagnostic should contain {needle:?}: {message}"
        );
    }
}

#[test]
fn conflict_span_names_the_earliest_incompatible_parameter() {
    let mut func: syn::ItemFn = parse_quote!(
        fn s(first: Harness<Ctx>, middle: &World, last: HarnessMut<Ctx>) {}
    );
    let mut placeholders = HashSet::new();

    let err: syn::Error = match extract_args(&mut func, &mut placeholders) {
        Err(err) => err,
        Ok(_) => panic!("a shared-then-exclusive signature must conflict"),
    };

    let message = err.to_string();
    assert!(
        message.contains("conflicting harness-context borrows"),
        "the conflict diagnostic is named: {message}"
    );
    assert!(
        message.contains("last") && message.contains("first"),
        "the diagnostic names both parameters: {message}"
    );
}
