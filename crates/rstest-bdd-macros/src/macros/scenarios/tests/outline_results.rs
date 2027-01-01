//! Unit tests for zero-case outlines and empty `scenarios!` results.

use std::collections::HashSet;

use proc_macro2::{Span, TokenStream};
use quote::quote;
#[cfg(feature = "compile-time-validation")]
use serial_test::serial;
use syn::LitStr;

use super::{
    super::{ScenarioProcessor, TagFilter, diagnostics::check_empty_results},
    TestContextArgs,
    scenario_facts,
    scenarios_args,
    test_context,
    write_feature,
};
#[cfg(feature = "compile-time-validation")]
use crate::{
    StepKeyword,
    validation::steps::{clear_registered_steps_for_tests, register_step},
};
use crate::{
    codegen::SharedPolicyDiagnostics,
    macros::scenarios::expand_scenarios_tokens,
    parsing::{feature::parse_and_load_feature, tags::TagExpression},
};

/// Build a resolved policy context for a synthetic scenario test.
fn test_resolutions() -> SharedPolicyDiagnostics {
    SharedPolicyDiagnostics::for_scenario(crate::codegen::ScenarioRequest {
        harness: None,
        attributes: None,
        facts: scenario_facts(),
    })
}

/// Expand one temporary feature directory and return its generated tokens.
fn expand_contents(contents: &str) -> Result<String, String> {
    let (temp, _) = write_feature(contents).map_err(|error| error.to_string())?;
    Ok(expand_scenarios_tokens(scenarios_args(temp.path())).to_string())
}

/// Process a flattened scenario index with no tag filter.
fn process_index(
    feature: &gherkin::Feature,
    ctx: &super::super::test_generation::ScenarioTestContext<'_>,
    index: usize,
) -> Result<Option<TokenStream>, TokenStream> {
    let mut used = HashSet::new();
    ScenarioProcessor {
        feature,
        ctx,
        used_names: &mut used,
        reserved_names: &[],
    }
    .process(index)
}

#[test]
fn bulk_skips_a_zero_case_outline_without_a_filter() -> Result<(), String> {
    let (_temp, feature_path) = write_feature(concat!(
        "Feature: Empty outline\n",
        "  Scenario Outline: Header only\n",
        "    Examples:\n",
        "      | num |\n",
    ))
    .map_err(|error| error.to_string())?;
    let feature =
        parse_and_load_feature(feature_path.as_path()).map_err(|error| error.to_string())?;
    let resolutions = test_resolutions();
    let context = test_context(TestContextArgs {
        feature_path: feature_path.as_path(),
        tag_filter: None,
        library_validation_names: None,
        resolutions: &resolutions,
    });

    let result = process_index(&feature.feature, &context, 0).map_err(|error| error.to_string())?;
    assert!(
        result.is_none(),
        "a zero-case outline must not produce a phantom bulk test",
    );
    Ok(())
}

#[test]
fn bulk_keeps_populated_sibling_when_zero_case_outline_is_skipped() -> Result<(), String> {
    let (_temp, feature_path) = write_feature(concat!(
        "Feature: Mixed outlines\n",
        "  Scenario Outline: Header only\n",
        "    Examples:\n",
        "      | num |\n",
        "  Scenario Outline: Populated\n",
        "    Examples:\n",
        "      | num |\n",
        "      | 7   |\n",
    ))
    .map_err(|error| error.to_string())?;
    let feature =
        parse_and_load_feature(feature_path.as_path()).map_err(|error| error.to_string())?;
    let resolutions = test_resolutions();
    let context = test_context(TestContextArgs {
        feature_path: feature_path.as_path(),
        tag_filter: None,
        library_validation_names: None,
        resolutions: &resolutions,
    });

    let first = process_index(&feature.feature, &context, 0).map_err(|error| error.to_string())?;
    let second = process_index(&feature.feature, &context, 1).map_err(|error| error.to_string())?;
    assert!(first.is_none(), "the header-only outline should be skipped");
    let second = second.ok_or_else(|| "the populated outline should generate".to_owned())?;
    let rendered = second.to_string();
    assert!(
        rendered.contains("fn example_populated") && rendered.contains("v_7"),
        "the populated sibling should emit its generated case: {rendered}",
    );
    Ok(())
}

#[test]
fn expand_reports_no_scenarios_for_an_unfiltered_empty_directory() -> Result<(), String> {
    let tokens = expand_contents(concat!(
        "Feature: Empty outline\n",
        "  Scenario Outline: Header only\n",
        "    Examples:\n",
        "      | num |\n",
    ))?;

    assert!(
        tokens.contains("compile_error") && tokens.contains("no scenarios found in"),
        "an empty unfiltered expansion should report the directory: {tokens}",
    );
    Ok(())
}

#[test]
fn expand_prefers_the_tag_filter_diagnostic() -> Result<(), String> {
    let (temp, _) = write_feature(concat!(
        "Feature: Empty outline\n",
        "  Scenario Outline: Header only\n",
        "    Examples:\n",
        "      | num |\n",
    ))
    .map_err(|error| error.to_string())?;
    let mut args = scenarios_args(temp.path());
    args.tag_filter = Some(LitStr::new("@none", Span::call_site()));
    let tokens = expand_scenarios_tokens(args).to_string();

    assert!(
        tokens.contains("no scenarios matched tag expression `@none`"),
        "a filtered empty result should keep its tag diagnostic: {tokens}",
    );
    assert!(
        !tokens.contains("no scenarios found in"),
        "the generic empty diagnostic must not replace the tag diagnostic: {tokens}",
    );
    Ok(())
}

#[test]
fn expand_rejects_duplicate_headers_in_bulk_outlines() -> Result<(), String> {
    let tokens = expand_contents(concat!(
        "Feature: Duplicate headers\n",
        "  Scenario Outline: Duplicate\n",
        "    Examples:\n",
        "      | num | num |\n",
        "      | 1   | 2   |\n",
    ))?;

    assert!(
        tokens.contains("Duplicate Examples header `num`")
            && tokens.contains("Examples block 1")
            && tokens.contains("Columns: [num, num]"),
        "scenarios! should reject duplicate emitting headers with block context: {tokens}",
    );
    Ok(())
}

#[test]
fn empty_result_check_reports_only_when_other_output_is_absent() {
    let dir = LitStr::new("features", Span::call_site());
    let one_test = vec![quote!(
        fn generated() {}
    )];

    // Start with no existing error so only the generated-test guard can
    // suppress the no-scenarios diagnostic.
    let mut errors = Vec::new();
    check_empty_results(&one_test, &mut errors, None, &dir);
    assert!(
        errors.is_empty(),
        "a generated test should suppress the no-scenarios error: {errors:?}",
    );

    let mut errors = vec![quote!(compile_error!("specific"))];
    check_empty_results(&[], &mut errors, None, &dir);
    assert_eq!(
        errors.len(),
        1,
        "an existing error should suppress the no-scenarios error",
    );

    let mut errors = Vec::new();
    check_empty_results(&[], &mut errors, None, &dir);
    let message = errors.first().map(ToString::to_string).unwrap_or_default();
    assert!(
        message.contains("no scenarios found in `features`"),
        "an unfiltered empty result must report the directory: {message}",
    );

    let filter = TagFilter {
        expr: TagExpression::parse("@none").expect("fixture tag expression should parse"),
        span: Span::call_site(),
        raw: "@none".to_owned(),
    };
    let mut errors = Vec::new();
    check_empty_results(&[], &mut errors, Some(&filter), &dir);
    let message = errors.first().map(ToString::to_string).unwrap_or_default();
    assert!(
        message.contains("no scenarios matched tag expression `@none`")
            && !message.contains("no scenarios found"),
        "tag filter diagnostic should take precedence: {message}",
    );
}

#[test]
#[cfg_attr(feature = "compile-time-validation", serial)]
fn bulk_renders_outline_values_without_rescanning_them() -> Result<(), String> {
    // The `second` column's value looks like the `first` reference, so a
    // double-substitution defect would emit `x` instead of `<first>` in the
    // generated step text. Both the title and the step must carry the value
    // verbatim.
    #[cfg(feature = "compile-time-validation")]
    clear_registered_steps_for_tests();
    #[cfg(feature = "compile-time-validation")]
    register_step(
        StepKeyword::Given,
        &LitStr::new("the pair <first> / <second>", Span::call_site()),
    );
    let tokens = expand_contents(concat!(
        "Feature: Reference-looking values\n",
        "  Scenario Outline: echo <first> then <second>\n",
        "    Given the pair <first> / <second>\n",
        "    Examples:\n",
        "      | first | second |\n",
        "      | x     | <first> |\n",
    ))?;

    #[cfg(feature = "compile-time-validation")]
    clear_registered_steps_for_tests();
    assert!(
        tokens.contains("echo x then <first>"),
        "the rendered title must keep a reference-looking value verbatim: {tokens}",
    );
    assert!(
        tokens.contains("the pair x / <first>"),
        "the rendered step must keep a reference-looking value verbatim: {tokens}",
    );
    Ok(())
}

/// Build one feature with a single outline of `rows` rows and `steps` steps.
fn large_outline_feature(rows: usize, steps: usize) -> String {
    use std::fmt::Write as _;

    let mut text = String::from("Feature: Large outline\n");
    text.push_str("  Scenario Outline: render <plan> for <item>\n");
    for index in 0..steps {
        // Writing to a String cannot fail; the formatted text has no I/O sink.
        let _ = writeln!(text, "    Given step {index} uses <plan> and <item>");
    }
    text.push_str("    Examples:\n      | plan | item  | count |\n");
    for index in 0..rows {
        let _ = writeln!(text, "      | plan{index} | item{index} | {index} |");
    }
    text
}

#[test]
#[cfg_attr(feature = "compile-time-validation", serial)]
fn large_outline_expands_within_a_bounded_time() -> Result<(), String> {
    // A realistic outline (40 rows, 6 steps) and a large one (400 rows, 12
    // steps) both expand through the shared plan. The bound is generous so a
    // contended host does not flake; the test's purpose is to pin that
    // expansion completes and that each row renders its own values.
    #[cfg(feature = "compile-time-validation")]
    clear_registered_steps_for_tests();
    #[cfg(feature = "compile-time-validation")]
    for index in 0..12 {
        register_step(
            StepKeyword::Given,
            &LitStr::new(
                &format!("step {index} uses <plan> and <item>"),
                Span::call_site(),
            ),
        );
    }
    for (rows, steps) in [(40usize, 6usize), (400, 12)] {
        let feature = large_outline_feature(rows, steps);
        let started = std::time::Instant::now();
        let tokens = expand_contents(&feature)?;
        let elapsed = started.elapsed();
        assert!(
            tokens.contains(&format!("render plan{} for item{}", rows - 1, rows - 1)),
            "the last row's title must render its own values: {rows} rows x {steps} steps",
        );
        assert!(
            tokens.contains(&format!(
                "step 0 uses plan{} and item{}",
                rows - 1,
                rows - 1
            )),
            "the last row's first step must render its own values: {rows} rows x {steps} steps",
        );
        assert!(
            elapsed < std::time::Duration::from_secs(60),
            "expanding {rows} rows x {steps} steps took {elapsed:?}, beyond the 60 s bound",
        );
    }
    #[cfg(feature = "compile-time-validation")]
    clear_registered_steps_for_tests();
    Ok(())
}
