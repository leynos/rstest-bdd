//! Assertion tests for generated Scenario Outline items.
//!
//! These pin how an outline's per-row metadata and compact case indices are
//! emitted, using direct token assertions rather than snapshots. The shared
//! fixture machinery (`SnapshotScenario`, `step`, `render`) and the snapshot
//! tests live in the parent module.

use gherkin::{Feature, GherkinEnv};

use super::*;
use crate::parsing::{
    examples::{ExampleTable, OutlineRow},
    feature::{ScenarioData, extract_scenario_steps_from_feature},
    tags::TagExpression,
};

#[test]
fn outline_without_placeholders_selects_per_row_metadata() {
    let attrs = Vec::new();
    let vis: syn::Visibility = syn::parse_quote!();
    let sig: syn::Signature =
        syn::parse_quote!(fn outline_without_placeholders(provider: &'static str));
    let block: syn::Block = syn::parse_quote!({});
    let tags = Vec::new();
    let config = SnapshotScenario {
        attrs: &attrs,
        vis: &vis,
        sig: &sig,
        block: &block,
        feature_path: "tests/features/snapshot.feature",
        scenario_name: "outline without placeholders",
        steps: vec![step(crate::StepKeyword::Given, "a plain step")],
        step_lines: vec![Some(15)],
        examples: Some(ExampleTable {
            headers: vec!["provider".to_owned()],
            rows: vec![
                OutlineRow::new(
                    vec!["preview".to_owned()],
                    vec!["@optional".to_owned(), "@allow_skipped".to_owned()],
                    Some("preview".to_owned()),
                    "outline without placeholders".to_owned(),
                ),
                OutlineRow::new(
                    vec!["stable".to_owned()],
                    vec!["@required".to_owned()],
                    Some("stable".to_owned()),
                    "outline without placeholders".to_owned(),
                ),
            ],
        }),
        line: 13,
        tags: &tags,
    }
    .config();

    let tokens = render(&config);
    for needle in [
        "__RSTEST_BDD_SCENARIO_TAGS_BY_CASE",
        "__RSTEST_BDD_ALLOW_SKIPPED_BY_CASE",
        "__rstest_bdd_case_idx",
        "@optional",
        "@required",
    ] {
        assert!(
            tokens.contains(needle),
            "outline without placeholders should emit {needle}: {tokens}",
        );
    }
    assert!(
        !tokens.contains("static __RSTEST_BDD_SCENARIO_TAGS :"),
        "a per-row outline must not emit one shared tag set: {tokens}",
    );
}

#[test]
fn outline_with_no_surviving_rows_keeps_the_regular_shape() {
    for rows in [
        Vec::new(),
        vec![OutlineRow::new(
            vec![String::new()],
            vec!["@block".to_owned()],
            None,
            String::new(),
        )],
    ] {
        let attrs = Vec::new();
        let vis: syn::Visibility = syn::parse_quote!();
        let sig: syn::Signature = syn::parse_quote!(fn empty_examples());
        let block: syn::Block = syn::parse_quote!({});
        let tags = Vec::new();
        let config = SnapshotScenario {
            attrs: &attrs,
            vis: &vis,
            sig: &sig,
            block: &block,
            feature_path: "tests/features/snapshot.feature",
            scenario_name: "empty examples",
            steps: vec![step(crate::StepKeyword::Given, "a plain step")],
            step_lines: vec![Some(17)],
            examples: Some(ExampleTable {
                headers: vec!["num".to_owned()],
                rows,
            }),
            line: 17,
            tags: &tags,
        }
        .config();

        let tokens = render(&config);
        assert!(
            !tokens.contains("__rstest_bdd_case_idx"),
            "an outline with no surviving rows must not add the hidden case index: {tokens}",
        );
        assert!(
            !tokens.contains("TAGS_BY_CASE"),
            "an outline with no surviving rows must keep the shared tag set: {tokens}",
        );
        assert!(
            tokens.contains("static __RSTEST_BDD_SCENARIO_TAGS"),
            "an outline with no surviving rows must emit the shared tags: {tokens}",
        );
    }
}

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
    let mut data = extract_scenario_steps_from_feature(&feature, Some(0))
        .expect("scenario extraction should succeed");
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
