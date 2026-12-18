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
use crate::parsing::examples::{BlockRow, ExampleBlock, ExampleTable};

/// A rendered scenario title under construction.
///
/// Wrapping the title keeps these builders from taking bare strings, so the
/// test module stays below `CodeScene`'s string-argument threshold and the
/// parameter names read as the domain concept they carry.
struct Title<'a>(&'a str);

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

/// One regular-scenario snapshot case: the inputs that differ between the
/// pinned examples.
struct RegularCase {
    /// Signature parsed for the generated function.
    signature: &'static str,
    /// Scenario title recorded in metadata.
    scenario_name: &'static str,
    /// Tags inherited by the scenario.
    tags: &'static [&'static str],
    /// Steps the scenario executes.
    steps: fn() -> Vec<ParsedStep>,
    /// One-based feature line for each step.
    step_lines: Vec<Option<u32>>,
    /// Whether the scenario allows an explicit skip.
    allow_skipped: bool,
    /// Scenario declaration line.
    line: u32,
    /// Optional `skip_unless` predicate.
    predicate: Option<syn::Path>,
    /// Snapshot name the case pins.
    snapshot: &'static str,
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
            rule_name: None,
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
            is_callable: false,
            resolutions: None,
            fallback_diagnostics: None,
            scope: quote::quote!(::rstest_bdd::StepScope::global()),
        }
    }
}

/// Render one regular-scenario case and pin its snapshot.
fn assert_regular_snapshot(case: RegularCase) {
    let attrs = Vec::new();
    let vis: syn::Visibility = syn::parse_quote!();
    let Ok(sig): Result<syn::Signature, _> = syn::parse_str(case.signature) else {
        panic!("regular fixture signature should parse");
    };
    let block: syn::Block = syn::parse_quote!({});
    let tags: Vec<String> = case.tags.iter().map(|tag| (*tag).to_owned()).collect();
    let steps = (case.steps)();
    let config = ScenarioConfig {
        attrs: &attrs,
        vis: &vis,
        sig: &sig,
        block: &block,
        feature_path: FeaturePath::new("tests/features/snapshot.feature".to_owned()),
        scenario_name: ScenarioName::new(case.scenario_name.to_owned()),
        rule_name: None,
        steps,
        step_lines: case.step_lines,
        examples: None,
        allow_skipped: case.allow_skipped,
        line: case.line,
        tags: &tags,
        runtime: RuntimeMode::Sync,
        attribute_runtime: RuntimeMode::Sync,
        return_kind: ScenarioReturnKind::Unit,
        harness: None,
        attributes: None,
        skip_unless: case.predicate.as_ref(),
        is_callable: false,
        resolutions: None,
        fallback_diagnostics: None,
        scope: quote::quote!(::rstest_bdd::StepScope::global()),
    };

    insta::assert_snapshot!(case.snapshot, render(&config));
}

#[test]
fn regular_scenario_item_is_stable() {
    assert_regular_snapshot(RegularCase {
        signature: "fn regular_snapshot()",
        scenario_name: "regular snapshot",
        tags: &["@smoke"],
        steps: || {
            vec![
                ParsedStep {
                    docstring: Some("a note".to_owned()),
                    table: Some(vec![vec!["cell".to_owned(), "value".to_owned()]]),
                    ..step(crate::StepKeyword::Given, "a precondition")
                },
                step(crate::StepKeyword::Then, "an outcome"),
            ]
        },
        step_lines: vec![Some(8), Some(9)],
        allow_skipped: false,
        line: 7,
        predicate: None,
        snapshot: "regular_scenario_item",
    });
}

/// Render a two-row outline with the supplied scenario name and row tags.
fn render_outline(title: &Title<'_>, line: u32, row_tags: &[Vec<String>]) -> String {
    let scenario_name = title.0;
    let attrs = Vec::new();
    let vis: syn::Visibility = syn::parse_quote!();
    let sig: syn::Signature = syn::parse_quote!(fn outline_snapshot(#[case] count: usize));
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
        // Each row is its own block so it can carry distinct tags, matching
        // how a real feature with per-block tags lowers.
        examples: Some(ExampleTable {
            blocks: vec![
                ExampleBlock {
                    headers: vec!["count".to_owned()],
                    rows: vec![BlockRow::new(
                        vec!["1".to_owned()],
                        Some("v_1".to_owned()),
                        format!("{scenario_name} 1"),
                        0,
                    )],
                    tags: row_tags.first().cloned().unwrap_or_default(),
                    ordinal: 0,
                    line: usize::try_from(line).unwrap_or(0),
                    name: None,
                },
                ExampleBlock {
                    headers: vec!["count".to_owned()],
                    rows: vec![BlockRow::new(
                        vec!["2".to_owned()],
                        Some("v_2".to_owned()),
                        format!("{scenario_name} 2"),
                        0,
                    )],
                    tags: row_tags.get(1).cloned().unwrap_or_default(),
                    ordinal: 1,
                    line: usize::try_from(line).unwrap_or(0),
                    name: None,
                },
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
    assert_regular_snapshot(RegularCase {
        signature: "fn guarded_snapshot()",
        scenario_name: "guarded snapshot",
        tags: &["@allow_skipped"],
        steps: || vec![step(crate::StepKeyword::Given, "a guarded step")],
        step_lines: vec![Some(10)],
        allow_skipped: true,
        line: 9,
        predicate: Some(syn::parse_quote!(gates::credentials_available)),
        snapshot: "scenario_with_skip_unless",
    });
}

#[test]
fn outline_scenario_item_is_stable() {
    insta::assert_snapshot!(
        "outline_scenario_item",
        render_outline(&Title("outline snapshot"), 11, &[Vec::new(), Vec::new()]),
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
        render_outline(&Title("tagged outline snapshot"), 15, &row_tags),
    );
}

mod outline_snapshots;

mod outline_titles;
