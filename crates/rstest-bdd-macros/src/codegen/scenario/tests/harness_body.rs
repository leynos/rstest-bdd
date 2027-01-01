//! Tests for the scenario body a harness-driven scenario hands to its harness.
//!
//! A harness decides how the body is driven, so the generated body must be
//! the async form and must pass the harness's run mode to every step. A
//! scenario without a harness must keep its direct synchronous or awaited
//! executor. These tests pin that selection for both scenario shapes, because
//! the regular and outline paths build their step loops separately.

use rstest::rstest;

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

/// The scenario shapes whose step loops are generated separately.
#[derive(Debug, Clone, Copy)]
enum Shape {
    /// A scenario with no Examples table.
    Regular,
    /// A scenario outline whose steps carry placeholders.
    Outline,
}

/// Render a scenario of the given shape, optionally under a harness.
fn render(shape: Shape, harness: Option<&syn::Path>) -> String {
    render_with(shape, harness, RuntimeMode::Sync)
}

/// Render a scenario of the given shape under the supplied execution runtime.
fn render_with(shape: Shape, harness: Option<&syn::Path>, runtime: RuntimeMode) -> String {
    let attrs = Vec::new();
    let vis: syn::Visibility = syn::parse_quote!();
    let block: syn::Block = syn::parse_quote!({});
    let tags = Vec::new();
    let (sig, text, examples): (syn::Signature, &str, Option<ExampleTable>) = match shape {
        Shape::Regular if runtime.is_async() => {
            (syn::parse_quote!(async fn rendered()), "a step", None)
        }
        Shape::Regular => (syn::parse_quote!(fn rendered()), "a step", None),
        Shape::Outline => (
            syn::parse_quote!(fn rendered(count: usize)),
            "I have <count> items",
            Some(ExampleTable {
                headers: vec!["count".to_owned()],
                rows: vec![OutlineRow::new(
                    vec!["1".to_owned()],
                    Vec::new(),
                    Some("v_1".to_owned()),
                    "I have 1 items".to_owned(),
                )],
            }),
        ),
    };
    let config = ScenarioConfig {
        attrs: &attrs,
        vis: &vis,
        sig: &sig,
        block: &block,
        feature_path: FeaturePath::new("tests/features/harness_body.feature".to_owned()),
        scenario_name: ScenarioName::new("harness body".to_owned()),
        rule_name: None,
        steps: vec![ParsedStep {
            text: text.to_owned(),
            ..blank()
        }],
        step_lines: vec![Some(1)],
        examples,
        line: 3,
        tags: &tags,
        allow_skipped: crate::codegen::scenario::scenario_allows_skip(&tags),
        runtime,
        attribute_runtime: runtime,
        return_kind: ScenarioReturnKind::Unit,
        harness,
        skip_unless: None,
        attributes: None,
        is_callable: false,
        resolutions: None,
        fallback_diagnostics: None,
        scope: quote::quote!(::rstest_bdd::StepScope::global()),
    };

    generate_scenario_code(
        &config,
        std::iter::empty(),
        std::iter::empty(),
        std::iter::empty(),
    )
    .to_string()
}

#[rstest]
#[case::regular(Shape::Regular)]
#[case::outline(Shape::Outline)]
fn harness_scenario_hands_over_an_async_body(#[case] shape: Shape) {
    let harness: syn::Path = syn::parse_quote!(rstest_bdd_harness::StdHarness);
    let output = render(shape, Some(&harness));

    assert!(
        output.contains("ScenarioRunner :: new_async"),
        "{shape:?}: the harness must receive the async body form: {output}"
    );
    assert!(
        !output.contains("ScenarioRunner :: new ("),
        "{shape:?}: a blocking-only body would deny the harness the awaited path: {output}"
    );
    assert!(
        output.contains("__rstest_bdd_run_mode : :: rstest_bdd_harness :: RunMode"),
        "{shape:?}: the body must accept the run mode from the harness API crate: {output}"
    );
    assert!(
        output.contains("run_plan_harness ("),
        "{shape:?}: the runner must be selected from the harness's run mode: {output}"
    );
    assert!(
        output.contains("ScenarioScope :: new (& mut ctx)"),
        "{shape:?}: the harness body must own a scenario scope across its body: {output}"
    );
    assert!(
        output.contains("run_plan_harness (& __rstest_bdd_plan , & mut __rstest_bdd_scope"),
        "{shape:?}: the bridge must borrow the scope the body owns: {output}"
    );
    assert!(
        output.contains("ScenarioRunMode :: from_is_async (__rstest_bdd_run_mode . is_async () ,)"),
        "{shape:?}: the bridge must receive the run mode the harness reports: {output}"
    );
    assert!(
        output.contains("run_plan_harness") && output.contains(". await"),
        "{shape:?}: the harness runner call must be awaited so an async step can suspend: {output}"
    );
    assert!(
        !output.contains("fn __rstest_bdd_execute_single_step"),
        "{shape:?}: no generated step executor may be emitted beside the harness call: {output}",
    );
}

#[rstest]
#[case::regular(Shape::Regular)]
#[case::outline(Shape::Outline)]
fn harness_scenario_records_a_pass_only_after_the_body_completes(#[case] shape: Shape) {
    let harness: syn::Path = syn::parse_quote!(rstest_bdd_harness::StdHarness);
    let output = render(shape, Some(&harness));

    assert!(
        output.contains("PassRecorder :: new (__rstest_bdd_plan , true)"),
        "{shape:?}: a harness body must require completion before recording a pass: {output}"
    );
    assert!(
        output.contains("__rstest_bdd_pass_recorder . complete (")
            && !output.contains("let __rstest_bdd_scenario_outcome"),
        "{shape:?}: completion must be the last thing the body reports: {output}"
    );
}

#[rstest]
#[case::regular(Shape::Regular)]
#[case::outline(Shape::Outline)]
fn an_awaited_scenario_without_a_harness_records_a_pass_only_after_completion(
    #[case] shape: Shape,
) {
    let output = render_with(shape, None, RuntimeMode::TokioCurrentThread);

    assert!(
        output.contains("PassRecorder :: new (__rstest_bdd_plan , true)"),
        "{shape:?}: dropping an awaited scenario at a suspension point must not record a pass: {output}"
    );
    assert!(
        output.contains(
            "let __rstest_bdd_scenario_outcome = (async { }) . await ; \
             __rstest_bdd_pass_recorder . complete (__rstest_bdd_scenario_outcome)"
        ),
        "{shape:?}: the awaited body must report completion before the recorder can drop: {output}"
    );
    assert!(
        !output.contains("ScenarioRunner"),
        "{shape:?}: no runner should be built without a harness: {output}"
    );
}

#[rstest]
#[case::regular(Shape::Regular)]
#[case::outline(Shape::Outline)]
fn scenario_without_a_harness_keeps_the_direct_executor(#[case] shape: Shape) {
    let output = render(shape, None);

    assert!(
        output.contains("run_plan_sync ("),
        "{shape:?}: a synchronous scenario should call the synchronous bridge: {output}"
    );
    assert!(
        output.contains("ScenarioScope :: new (& mut ctx)"),
        "{shape:?}: the generated test must own a scenario scope across its body: {output}"
    );
    assert!(
        output.contains("run_plan_sync (& __rstest_bdd_plan , & mut __rstest_bdd_scope"),
        "{shape:?}: the bridge must borrow the scope the test owns: {output}"
    );
    assert!(
        !output.contains("__rstest_bdd_run_mode"),
        "{shape:?}: no run mode exists without a harness to report one: {output}"
    );
    assert!(
        !output.contains("ScenarioRunner"),
        "{shape:?}: no runner should be built without a harness: {output}"
    );
    assert!(
        output.contains("PassRecorder :: new (__rstest_bdd_plan , false)"),
        "{shape:?}: a test function that cannot be abandoned records its pass on drop: {output}"
    );
}

#[test]
fn harness_body_keeps_the_user_block_in_a_synchronous_closure() {
    // The generated body is an async future, so a bare block would make
    // `.await` legal in a scenario function the author declared without
    // `async`. Wrapping the block in a synchronous closure keeps that
    // rejection: the expansion must contain `(|| { <block> })()` and must not
    // contain the block unwrapped inside the async body.
    let attrs = Vec::new();
    let vis: syn::Visibility = syn::parse_quote!();
    let block: syn::Block = syn::parse_quote!({
        async {}.await;
    });
    let tags = Vec::new();
    let sig: syn::Signature = syn::parse_quote!(fn rendered());
    let harness: syn::Path = syn::parse_quote!(rstest_bdd_harness_tokio::TokioHarness);
    let config = ScenarioConfig {
        attrs: &attrs,
        vis: &vis,
        sig: &sig,
        block: &block,
        feature_path: FeaturePath::new("tests/features/harness_body.feature".to_owned()),
        scenario_name: ScenarioName::new("harness body".to_owned()),
        rule_name: None,
        steps: vec![ParsedStep {
            text: "a step".to_owned(),
            ..blank()
        }],
        step_lines: vec![Some(1)],
        examples: None,
        line: 3,
        tags: &tags,
        allow_skipped: crate::codegen::scenario::scenario_allows_skip(&tags),
        runtime: RuntimeMode::Sync,
        attribute_runtime: RuntimeMode::Sync,
        return_kind: ScenarioReturnKind::Unit,
        harness: Some(&harness),
        skip_unless: None,
        attributes: None,
        is_callable: false,
        resolutions: None,
        fallback_diagnostics: None,
        scope: quote::quote!(::rstest_bdd::StepScope::global()),
    };
    let output = generate_scenario_code(
        &config,
        std::iter::empty(),
        std::iter::empty(),
        std::iter::empty(),
    )
    .to_string();

    assert!(
        output.contains("(|| { async { } . await ; }) ()"),
        "the user block must stay inside a synchronous closure: {output}"
    );
    assert!(
        !output.contains("async move { async { } . await ; }"),
        "the user block must not be placed directly in the async body: {output}"
    );
}
