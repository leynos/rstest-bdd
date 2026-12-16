//! Compact-index regression for a filtered outline with a blank separator row.
//!
//! Split from the snapshot suite to keep that module within the 400-line cap.
//! The fixtures and assembler live in the parent module and are visible here.

use gherkin::{Feature, GherkinEnv};

use super::{SnapshotScenario, render};
use crate::parsing::{
    feature::{ScenarioData, extract_scenario_steps},
    tags::TagExpression,
};

#[test]
fn filtered_rows_with_a_blank_separator_share_compact_indices() {
    let feature = Feature::parse(
        concat!(
            "Feature: dense indices\n",
            "  Scenario Outline: check <provider>\n",
            "    Given the <provider> integration\n",
            "    @drop\n",
            "    Examples: dropped\n",
            "      | provider |\n",
            "      | dropped  |\n",
            "    @keep\n",
            "    Examples: kept\n",
            "      | provider |\n",
            "      |          |\n",
            "      | preview  |\n",
        ),
        GherkinEnv::default(),
    )
    .expect("fixture feature should parse");
    let mut data =
        extract_scenario_steps(&feature, Some(0)).expect("scenario extraction should succeed");
    let expression = TagExpression::parse("@keep").expect("tag expression should parse");
    assert!(
        data.filter_by_tags(&expression),
        "the kept block should survive the filter",
    );

    let ScenarioData {
        name,
        rule_name: _,
        steps,
        step_lines,
        examples,
        tags,
        line,
    } = data;
    let attrs = Vec::new();
    let vis: syn::Visibility = syn::parse_quote!();
    let sig: syn::Signature = syn::parse_quote!(fn filtered_outline(provider: &'static str));
    let block: syn::Block = syn::parse_quote!({});
    let config = SnapshotScenario {
        attrs: &attrs,
        vis: &vis,
        sig: &sig,
        block: &block,
        feature_path: "tests/features/dense.feature",
        scenario_name: &name,
        step_lines,
        steps,
        examples,
        line,
        tags: &tags,
    }
    .config();

    let tokens = render(&config);
    assert_dense_case_tokens(&tokens);
}

/// Assert one compact case carries the surviving row's steps and tags.
fn assert_dense_case_tokens(tokens: &str) {
    assert_eq!(
        tokens.matches("# [case ::").count(),
        1,
        "the dropped block and blank row must not generate cases: {tokens}",
    );
    // Rows are named from their Examples block and cells, and the index is the
    // compact position after the dropped block and blank row are removed.
    assert!(
        tokens.contains("# [case :: kept_preview (0usize , \"preview\")]"),
        "the surviving row must keep its name and compact case index zero: {tokens}",
    );
    assert!(
        tokens.contains("\"the preview integration\""),
        "the substituted step must come from the surviving row: {tokens}",
    );
    assert!(
        tokens.contains("\"@keep\""),
        "the surviving row metadata must carry its block tag: {tokens}",
    );
    assert!(
        !tokens.contains("@drop") && !tokens.contains("dropped"),
        "the removed block must not leak into any generated token: {tokens}",
    );
}
