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
use crate::parsing::examples::{ExampleRowRecord, ExampleTable};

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

#[test]
fn regular_scenario_item_is_stable() {
    let attrs = Vec::new();
    let vis: syn::Visibility = syn::parse_quote!();
    let sig: syn::Signature = syn::parse_quote!(fn regular_snapshot());
    let block: syn::Block = syn::parse_quote!({});
    let tags = vec!["@smoke".to_owned()];
    let steps = vec![
        ParsedStep {
            docstring: Some("a note".to_owned()),
            table: Some(vec![vec!["cell".to_owned(), "value".to_owned()]]),
            ..step(crate::StepKeyword::Given, "a precondition")
        },
        step(crate::StepKeyword::Then, "an outcome"),
    ];
    let config = ScenarioConfig {
        attrs: &attrs,
        vis: &vis,
        sig: &sig,
        block: &block,
        feature_path: FeaturePath::new("tests/features/snapshot.feature".to_owned()),
        scenario_name: ScenarioName::new("regular snapshot".to_owned()),
        steps,
        examples: None,
        allow_skipped: false,
        line: 7,
        tags: &tags,
        runtime: RuntimeMode::Sync,
        attribute_runtime: RuntimeMode::Sync,
        return_kind: ScenarioReturnKind::Unit,
        harness: None,
        attributes: None,
        resolutions: None,
        fallback_diagnostics: None,
        scope: quote::quote!(::rstest_bdd::StepScope::global()),
    };

    insta::assert_snapshot!("regular_scenario_item", render(&config));
}

#[test]
fn outline_scenario_item_is_stable() {
    let attrs = Vec::new();
    let vis: syn::Visibility = syn::parse_quote!();
    let sig: syn::Signature = syn::parse_quote!(fn outline_snapshot(count: usize));
    let block: syn::Block = syn::parse_quote!({});
    let tags = Vec::new();
    let steps = vec![step(crate::StepKeyword::Given, "I have <count> items")];
    let examples = ExampleTable {
        headers: vec!["count".to_owned()],
        rows: vec![
            ExampleRowRecord {
                values: vec!["1".to_owned()],
                tags: Vec::new(),
                display_name: "outline snapshot".to_owned(),
            },
            ExampleRowRecord {
                values: vec!["2".to_owned()],
                tags: Vec::new(),
                display_name: "outline snapshot".to_owned(),
            },
        ],
    };
    let config = ScenarioConfig {
        attrs: &attrs,
        vis: &vis,
        sig: &sig,
        block: &block,
        feature_path: FeaturePath::new("tests/features/snapshot.feature".to_owned()),
        scenario_name: ScenarioName::new("outline snapshot".to_owned()),
        steps,
        examples: Some(examples),
        allow_skipped: false,
        line: 11,
        tags: &tags,
        runtime: RuntimeMode::Sync,
        attribute_runtime: RuntimeMode::Sync,
        return_kind: ScenarioReturnKind::Unit,
        harness: None,
        attributes: None,
        resolutions: None,
        fallback_diagnostics: None,
        scope: quote::quote!(::rstest_bdd::StepScope::global()),
    };

    insta::assert_snapshot!("outline_scenario_item", render(&config));
}

/// Build the shared strings and syntax needed by the focused outline tests.
struct OutlineFixture {
    attrs: Vec<syn::Attribute>,
    vis: syn::Visibility,
    sig: syn::Signature,
    block: syn::Block,
    tags: Vec<String>,
}

impl OutlineFixture {
    fn new(signature: &str) -> Self {
        let Ok(sig) = syn::parse_str(signature) else {
            panic!("outline fixture signature should parse");
        };
        Self {
            attrs: Vec::new(),
            vis: syn::parse_quote!(),
            sig,
            block: syn::parse_quote!({}),
            tags: Vec::new(),
        }
    }

    /// Build a synchronous scenario configuration around this fixture.
    ///
    /// The fixture owns the syntax and tags; `case` carries the scenario's
    /// own feature path, title, steps, rows, and line so the shared
    /// configuration boilerplate is not repeated in every focused test.
    fn config(&self, case: OutlineCase) -> ScenarioConfig<'_> {
        ScenarioConfig {
            attrs: &self.attrs,
            vis: &self.vis,
            sig: &self.sig,
            block: &self.block,
            feature_path: case.feature_path,
            scenario_name: case.scenario_name,
            steps: case.steps,
            examples: Some(case.examples),
            allow_skipped: false,
            line: case.line,
            tags: &self.tags,
            runtime: RuntimeMode::Sync,
            attribute_runtime: RuntimeMode::Sync,
            return_kind: ScenarioReturnKind::Unit,
            harness: None,
            attributes: None,
            resolutions: None,
            fallback_diagnostics: None,
            scope: quote::quote!(::rstest_bdd::StepScope::global()),
        }
    }
}

/// The scenario-specific inputs for an outline configuration.
struct OutlineCase {
    feature_path: FeaturePath,
    scenario_name: ScenarioName,
    steps: Vec<ParsedStep>,
    examples: ExampleTable,
    line: u32,
}

fn record(values: &[&str], display_name: &str) -> ExampleRowRecord {
    ExampleRowRecord {
        values: values.iter().map(|value| (*value).to_owned()).collect(),
        tags: Vec::new(),
        display_name: display_name.to_owned(),
    }
}

#[test]
fn title_only_placeholder_renders_per_row_names() {
    let fixture = OutlineFixture::new("fn title_only(plan: &'static str)");
    let steps = vec![step(crate::StepKeyword::Given, "a supported plan")];
    let examples = ExampleTable {
        headers: vec!["plan".to_owned()],
        rows: vec![
            record(&["basic"], "Accept the basic plan"),
            record(&["pro"], "Accept the pro plan"),
        ],
    };
    let config = fixture.config(OutlineCase {
        feature_path: FeaturePath::new("tests/features/title_only.feature".to_owned()),
        scenario_name: ScenarioName::new("Accept the <plan> plan".to_owned()),
        steps,
        examples,
        line: 3,
    });

    let rendered = render(&config);

    assert!(
        rendered.contains("Accept the basic plan"),
        "the first row's rendered name must be emitted: {rendered}"
    );
    assert!(
        rendered.contains("Accept the pro plan"),
        "the second row's rendered name must be emitted: {rendered}"
    );
    assert!(
        rendered.contains("__RSTEST_BDD_SCENARIO_NAMES"),
        "an outline must emit the per-row name array: {rendered}"
    );
    assert!(
        rendered.contains("__rstest_bdd_case_idx"),
        "the hidden case index must select the row's name: {rendered}"
    );
    assert!(
        !rendered.contains("Accept the <plan> plan"),
        "the template must not reach the runtime: {rendered}"
    );
}

#[test]
fn placeholder_free_outline_binds_the_declaration_name() {
    let fixture = OutlineFixture::new("fn plain_outline(num: &'static str)");
    let steps = vec![step(crate::StepKeyword::Given, "a precondition")];
    let examples = ExampleTable {
        headers: vec!["num".to_owned()],
        rows: vec![
            record(&["1"], "Plain outline"),
            record(&["2"], "Plain outline"),
        ],
    };
    let config = fixture.config(OutlineCase {
        feature_path: FeaturePath::new("tests/features/plain_outline.feature".to_owned()),
        scenario_name: ScenarioName::new("Plain outline".to_owned()),
        steps,
        examples,
        line: 5,
    });

    let rendered = render(&config);

    assert!(
        rendered.contains("Plain outline"),
        "the declaration name must reach the runtime: {rendered}"
    );
    assert!(
        !rendered.contains("__RSTEST_BDD_SCENARIO_NAMES"),
        "a placeholder-free outline needs no per-row name array: {rendered}"
    );
}

#[test]
fn blank_rows_do_not_shift_indexed_cases() {
    let fixture = OutlineFixture::new("fn shifted(count: &'static str)");
    let steps = vec![step(crate::StepKeyword::Given, "I have <count> items")];
    let examples = ExampleTable {
        headers: vec!["count".to_owned()],
        rows: vec![
            record(&["1"], "I have 1 items"),
            record(&[""], "I have  items"),
            record(&["2"], "I have 2 items"),
        ],
    };
    let config = fixture.config(OutlineCase {
        feature_path: FeaturePath::new("tests/features/shifted.feature".to_owned()),
        scenario_name: ScenarioName::new("I have <count> items".to_owned()),
        steps,
        examples,
        line: 7,
    });

    let rendered = render(&config);

    assert!(
        rendered.contains("# [case (0usize , \"1\")]"),
        "the first value row keeps case index 0: {rendered}"
    );
    assert!(
        rendered.contains("# [case (1usize , \"2\")]"),
        "the second value row is compacted to case index 1: {rendered}"
    );
    assert!(
        !rendered.contains("2usize"),
        "the blank separator row must not occupy a case index: {rendered}"
    );
}
