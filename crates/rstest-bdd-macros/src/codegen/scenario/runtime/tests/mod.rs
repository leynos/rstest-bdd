//! Tests for the runtime scaffolding code generation.
//!
//! Generated scenarios are static declarations plus calls into the runtime
//! bridge. These tests pin the declaration shapes and that the runner call
//! matches the execution shape, so a change to the bridge surface is caught
//! without expanding a whole macro item.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use rstest::rstest;

use super::{
    generators::{
        RunShape,
        generate_plan_binding,
        generate_regular_plan_declarations,
        generate_reporting_binding,
        generate_run_call,
    },
    types::ProcessedSteps,
};
use crate::codegen::scenario::ScenarioReturnKind;

mod name_binding;

/// Render tokens to their string form for assertions.
fn rendered(tokens: &TokenStream2) -> String { tokens.to_string() }

#[test]
fn regular_declarations_keep_the_step_scope_and_step_sources() {
    let scope = quote!(::rstest_bdd::StepScope::global());
    let steps = ProcessedSteps {
        keyword_tokens: vec![quote!(::rstest_bdd::StepKeyword::Given)],
        values: vec![quote!("a step")],
        docstrings: vec![quote!(None)],
        tables: vec![quote!(None)],
        step_lines: vec![quote!(Some(4))],
        step_sources: vec![quote!(("Given", "a step"))],
    };
    let tokens = generate_regular_plan_declarations(&steps, &scope);
    let rendered = rendered(&tokens);
    assert!(
        rendered.contains("__RSTEST_BDD_STEP_SCOPE"),
        "the scenario step scope must be declared: {rendered}"
    );
    assert!(
        rendered.contains("Some (4)"),
        "the step line must be folded into the five-tuple row: {rendered}"
    );
    assert!(
        rendered.contains("__RSTEST_BDD_STEP_SOURCES"),
        "the authored step sources must be declared: {rendered}"
    );
    assert!(
        rendered.contains("__RSTEST_BDD_STEPS"),
        "the static step table must be declared: {rendered}"
    );
}

#[test]
fn plan_binding_calls_macro_plan_with_the_declared_steps() {
    let rendered = rendered(&generate_plan_binding());
    assert!(
        rendered.contains("macro_plan"),
        "the plan must be lowered by macro_plan: {rendered}"
    );
    assert!(
        rendered.contains("__rstest_bdd_steps"),
        "the plan must borrow the selected row's declared steps: {rendered}"
    );
    assert!(
        rendered.contains("MacroPlanSpec"),
        "the plan must be built from a named-field spec: {rendered}"
    );
    assert!(
        rendered.contains("__RSTEST_BDD_STEP_SCOPE"),
        "the plan must carry the scenario's step scope: {rendered}"
    );
}

#[rstest]
#[case::sync(RunShape::Blocking, "run_plan_sync", false)]
#[case::async_run(RunShape::Awaited, "run_plan_async", true)]
fn run_call_matches_the_execution_shape(
    #[case] shape: RunShape,
    #[case] bridge: &str,
    #[case] awaits: bool,
) {
    let rendered = rendered(&generate_run_call(shape));
    assert!(
        rendered.contains(bridge),
        "the scenario must call the {bridge} bridge: {rendered}"
    );
    assert_eq!(
        rendered.contains("await"),
        awaits,
        "only an awaited scenario awaits its runner call: {rendered}"
    );
    assert_eq!(
        rendered.ends_with(". await"),
        awaits,
        "only an awaited scenario ends in an awaited call: {rendered}"
    );
}

#[test]
fn harness_run_call_selects_the_mode_from_the_harness_run_mode() {
    let rendered = rendered(&generate_run_call(RunShape::HarnessSelected));
    assert!(
        rendered.contains("run_plan_harness"),
        "a harness scenario must call the harness bridge: {rendered}"
    );
    assert!(
        rendered.contains("__rstest_bdd_run_mode"),
        "the bridge must receive the harness's run mode: {rendered}"
    );
    assert!(
        rendered.ends_with(". await"),
        "the harness body is always async: {rendered}"
    );
}

#[test]
fn reporting_binding_selects_example_pairs_only_for_outlines() {
    let plain = rendered(&generate_reporting_binding(None, false));
    assert!(
        plain.contains("FailureReporting"),
        "the plain binding must build a FailureReporting value: {plain}"
    );
    assert!(
        plain.contains("example_pairs : :: core :: option :: Option :: None"),
        "a regular scenario has no example pairs: {plain}"
    );
    let outline = rendered(&generate_reporting_binding(Some("A rule"), true));
    assert!(
        outline.contains("__RSTEST_BDD_EXAMPLE_PAIRS [__rstest_bdd_case_idx]"),
        "an outline must index its row's example pairs by case index: {outline}"
    );
    assert!(
        outline.contains("A rule"),
        "the rule name must be carried into the reporting value: {outline}"
    );
}

#[test]
fn return_kind_reports_fallibility() {
    assert!(
        !ScenarioReturnKind::Unit.is_fallible(),
        "a unit body is infallible"
    );
    assert!(
        ScenarioReturnKind::ResultUnit.is_fallible(),
        "a Result body is fallible"
    );
}
