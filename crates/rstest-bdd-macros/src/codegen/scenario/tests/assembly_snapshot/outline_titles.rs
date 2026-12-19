//! Assertion tests for outline titles interpolated per examples row.
//!
//! `OutlineFixture` owns the syntax and tags shared by these cases, so each
//! test supplies only the scenario's own feature path, title, steps, rows, and
//! line. The tests pin how a title-only placeholder, a placeholder-free title,
//! and a blank separator row reach the rendered item.

use super::*;
use crate::parsing::examples::{ExampleTable, OutlineRow};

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
            rule_name: None,
            step_lines: vec![Some(case.line); case.steps.len()],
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
            skip_unless: None,
            is_callable: false,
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

fn record(values: &[&str], display_name: &str) -> OutlineRow {
    let cells: Vec<String> = values.iter().map(|value| (*value).to_owned()).collect();
    let case_name = cells
        .iter()
        .any(|cell| !cell.is_empty())
        .then(|| "row".to_owned());
    OutlineRow::new(cells, Vec::new(), case_name, display_name.to_owned())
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
        rendered.contains("(0usize , \"1\")"),
        "the first value row keeps case index 0: {rendered}"
    );
    assert!(
        rendered.contains("(1usize , \"2\")"),
        "the second value row is compacted to case index 1: {rendered}"
    );
    assert!(
        !rendered.contains("2usize"),
        "the blank separator row must not occupy a case index: {rendered}"
    );
}
