//! Snapshots pinning the assembled item for both scenario shapes.
//!
//! `generate_scenario_code` selects a regular or an outline path. Both must
//! emit the same item envelope and differ only in their case attributes and
//! the finalized signature. These snapshots fix the whole rendered item so a
//! change in assembly order, metadata projection, or step token shape shows up
//! as a reviewable diff.

use super::{
    FeaturePath,
    ParsedStep,
    RuntimeMode,
    ScenarioConfig,
    ScenarioName,
    ScenarioReturnKind,
    blank,
    generate_scenario_code,
};
use crate::parsing::examples::{ExampleTable, OutlineRow};

/// Build a parsed step with the supplied keyword and text.
fn step(keyword: crate::StepKeyword, text: &str) -> ParsedStep {
    ParsedStep {
        keyword,
        text: text.to_owned(),
        ..blank()
    }
}

/// Render one scenario configuration through the public codegen entry point.
fn render(config: &ScenarioConfig<'_>) -> String {
    generate_scenario_code(
        config,
        std::iter::empty(),
        std::iter::empty(),
        std::iter::empty(),
    )
    .to_string()
}

/// The shape-specific inputs to one snapshot scenario.
struct SnapshotScenario<'a> {
    /// Attributes on the annotated function.
    attrs: &'a [syn::Attribute],
    /// Visibility of the generated item.
    vis: &'a syn::Visibility,
    /// Signature of the annotated function.
    sig: &'a syn::Signature,
    /// Body of the annotated function.
    block: &'a syn::Block,
    /// Feature path recorded in the generated metadata.
    feature_path: &'a str,
    /// Scenario name recorded in the generated metadata.
    scenario_name: &'a str,
    /// Parsed scenario steps.
    steps: Vec<ParsedStep>,
    /// One source line per parsed step, in step order.
    step_lines: Vec<Option<u32>>,
    /// Examples table for an outline.
    examples: Option<ExampleTable>,
    /// Source line of the scenario.
    line: u32,
    /// Effective feature and scenario tags.
    tags: &'a [String],
}

impl<'a> SnapshotScenario<'a> {
    /// Project the shape-specific inputs into the shared codegen configuration.
    fn config(self) -> ScenarioConfig<'a> {
        ScenarioConfig {
            attrs: self.attrs,
            vis: self.vis,
            sig: self.sig,
            block: self.block,
            feature_path: FeaturePath::new(self.feature_path.to_owned()),
            scenario_name: ScenarioName::new(self.scenario_name.to_owned()),
            steps: self.steps,
            step_lines: self.step_lines,
            examples: self.examples,
            line: self.line,
            tags: self.tags,
            allow_skipped: crate::codegen::scenario::scenario_allows_skip(self.tags),
            runtime: RuntimeMode::Sync,
            attribute_runtime: RuntimeMode::Sync,
            return_kind: ScenarioReturnKind::Unit,
            harness: None,
            attributes: None,
            skip_unless: None,
            resolutions: None,
            fallback_diagnostics: None,
            scope: quote::quote!(::rstest_bdd::StepScope::global()),
        }
    }
}

#[test]
fn regular_scenario_item_is_stable() {
    let attrs = Vec::new();
    let vis: syn::Visibility = syn::parse_quote!();
    let sig: syn::Signature = syn::parse_quote!(fn regular_snapshot());
    let block: syn::Block = syn::parse_quote!({});
    let tags = vec!["@smoke".to_owned()];
    let config = SnapshotScenario {
        attrs: &attrs,
        vis: &vis,
        sig: &sig,
        block: &block,
        feature_path: "tests/features/snapshot.feature",
        scenario_name: "regular snapshot",
        steps: vec![
            ParsedStep {
                docstring: Some("a note".to_owned()),
                table: Some(vec![vec!["cell".to_owned(), "value".to_owned()]]),
                ..step(crate::StepKeyword::Given, "a precondition")
            },
            step(crate::StepKeyword::Then, "an outcome"),
        ],
        step_lines: vec![Some(8), Some(9)],
        examples: None,
        line: 7,
        tags: &tags,
    }
    .config();

    insta::assert_snapshot!("regular_scenario_item", render(&config));
}

/// Render a two-row outline with the supplied scenario name and row tags.
fn render_outline(scenario_name: &str, line: u32, row_tags: &[Vec<String>]) -> String {
    let attrs = Vec::new();
    let vis: syn::Visibility = syn::parse_quote!();
    let sig: syn::Signature = syn::parse_quote!(fn outline_snapshot(count: usize));
    let block: syn::Block = syn::parse_quote!({});
    let tags = Vec::new();
    let config = SnapshotScenario {
        attrs: &attrs,
        vis: &vis,
        sig: &sig,
        block: &block,
        feature_path: "tests/features/snapshot.feature",
        scenario_name,
        steps: vec![step(crate::StepKeyword::Given, "I have <count> items")],
        // The step sits one line below the scenario declaration.
        step_lines: vec![Some(line + 1)],
        examples: Some(ExampleTable {
            headers: vec!["count".to_owned()],
            // Tag the rows through the owning Examples block, so each row
            // carries the merged set exactly as extraction would.
            rows: vec![
                OutlineRow::new(
                    vec!["1".to_owned()],
                    row_tags.first().cloned().unwrap_or_default(),
                    Some("v_1".to_owned()),
                ),
                OutlineRow::new(
                    vec!["2".to_owned()],
                    row_tags.get(1).cloned().unwrap_or_default(),
                    Some("v_2".to_owned()),
                ),
            ],
        }),
        line,
        tags: &tags,
    }
    .config();
    render(&config)
}

#[test]
fn scenario_with_skip_unless_is_stable() {
    let attrs = Vec::new();
    let vis: syn::Visibility = syn::parse_quote!();
    let sig: syn::Signature = syn::parse_quote!(fn guarded_snapshot());
    let block: syn::Block = syn::parse_quote!({});
    let tags = vec!["@allow_skipped".to_owned()];
    let steps = vec![step(crate::StepKeyword::Given, "a guarded step")];
    let predicate: syn::Path = syn::parse_quote!(gates::credentials_available);
    let config = ScenarioConfig {
        attrs: &attrs,
        vis: &vis,
        sig: &sig,
        block: &block,
        feature_path: FeaturePath::new("tests/features/snapshot.feature".to_owned()),
        scenario_name: ScenarioName::new("guarded snapshot".to_owned()),
        steps,
        step_lines: vec![Some(10)],
        examples: None,
        line: 9,
        tags: &tags,
        allow_skipped: crate::codegen::scenario::scenario_allows_skip(&tags),
        runtime: RuntimeMode::Sync,
        attribute_runtime: RuntimeMode::Sync,
        return_kind: ScenarioReturnKind::Unit,
        harness: None,
        attributes: None,
        skip_unless: Some(&predicate),
        resolutions: None,
        fallback_diagnostics: None,
        scope: quote::quote!(::rstest_bdd::StepScope::global()),
    };

    insta::assert_snapshot!("scenario_with_skip_unless", render(&config));
}

#[test]
fn outline_scenario_item_is_stable() {
    insta::assert_snapshot!(
        "outline_scenario_item",
        render_outline("outline snapshot", 11, &[Vec::new(), Vec::new()]),
    );
}

#[test]
fn tagged_outline_scenario_item_is_stable() {
    let row_tags = vec![
        vec!["@optional".to_owned(), "@allow_skipped".to_owned()],
        vec!["@required".to_owned()],
    ];
    insta::assert_snapshot!(
        "tagged_outline_scenario_item",
        render_outline("tagged outline snapshot", 15, &row_tags),
    );
}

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
                ),
                OutlineRow::new(
                    vec!["stable".to_owned()],
                    vec!["@required".to_owned()],
                    Some("stable".to_owned()),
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

#[path = "assembly_snapshot/dense_index.rs"]
mod dense_index;
