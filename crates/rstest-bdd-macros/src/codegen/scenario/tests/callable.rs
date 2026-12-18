//! Tests pinning callable scenario emission.
//!
//! Callable output must contain the shared runner and the user's function
//! envelope while omitting every generated test attribute and the GPUI return
//! adaptation. The ordinary-emission control shows the assertions can fail.

use super::{
    FeaturePath,
    RuntimeMode,
    ScenarioConfig,
    ScenarioName,
    ScenarioReturnKind,
    blank,
    generate_scenario_code,
};
use crate::codegen::SharedPolicyDiagnostics;

/// Render one scenario configuration as text.
fn render(config: &ScenarioConfig<'_>) -> String {
    generate_scenario_code(
        config,
        std::iter::empty(),
        std::iter::empty(),
        std::iter::empty(),
    )
    .to_string()
}

/// Build a minimal scenario configuration for one emission case.
struct Case<'a> {
    /// The scenario's signature.
    sig: &'a syn::Signature,
    /// Whether callable emission is selected.
    is_callable: bool,
    /// The runtime used for test-attribute resolution.
    attribute_runtime: RuntimeMode,
    /// The optional harness adapter path.
    harness: Option<&'a syn::Path>,
    /// The scenario body return shape.
    return_kind: ScenarioReturnKind,
}

impl Case<'_> {
    /// Render the case through the public codegen entry point.
    fn render(&self) -> String {
        let attrs = Vec::new();
        let vis: syn::Visibility = syn::parse_quote!();
        let block: syn::Block = syn::parse_quote!({});
        let tags = Vec::new();
        let resolutions = SharedPolicyDiagnostics::resolve_api(self.harness, None);
        let config = ScenarioConfig {
            attrs: &attrs,
            vis: &vis,
            sig: self.sig,
            block: &block,
            feature_path: FeaturePath::new("tests/features/callable.feature".to_owned()),
            scenario_name: ScenarioName::new("callable scenario".to_owned()),
            rule_name: None,
            steps: vec![blank()],
            step_lines: vec![Some(1)],
            examples: None,
            allow_skipped: false,
            line: 1,
            tags: &tags,
            runtime: RuntimeMode::Sync,
            attribute_runtime: self.attribute_runtime,
            return_kind: self.return_kind,
            harness: self.harness,
            attributes: None,
            skip_unless: None,
            is_callable: self.is_callable,
            resolutions: Some(&resolutions),
            fallback_diagnostics: None,
            scope: quote::quote!(::rstest_bdd::StepScope::global()),
        };
        render(&config)
    }
}

#[test]
fn callable_emission_omits_every_test_attribute() {
    let sig: syn::Signature = syn::parse_quote!(fn callable_example());
    let output = Case {
        sig: &sig,
        is_callable: true,
        attribute_runtime: RuntimeMode::TokioCurrentThread,
        harness: None,
        return_kind: ScenarioReturnKind::Unit,
    }
    .render();

    assert!(
        !output.contains("rstest :: rstest"),
        "callable output must not contain the rstest attribute: {output}"
    );
    assert!(
        !output.contains("tokio :: test"),
        "callable output must not contain a Tokio test attribute: {output}"
    );
    assert!(
        !output.contains("gpui :: test"),
        "callable output must not contain a GPUI test attribute: {output}"
    );
    assert!(
        output.contains("__RSTEST_BDD_FEATURE_PATH"),
        "callable output must retain the scenario runner metadata: {output}"
    );
    assert!(
        output.contains("fn callable_example"),
        "callable output must keep the annotated name: {output}"
    );
}

#[test]
fn ordinary_emission_still_emits_rstest() {
    let sig: syn::Signature = syn::parse_quote!(fn ordinary_example());
    let output = Case {
        sig: &sig,
        is_callable: false,
        attribute_runtime: RuntimeMode::Sync,
        harness: None,
        return_kind: ScenarioReturnKind::Unit,
    }
    .render();

    assert!(
        output.contains("rstest :: rstest"),
        "the control case must still emit the rstest attribute: {output}"
    );
}

#[test]
fn callable_emission_overrides_a_tokio_harness_default() {
    let sig: syn::Signature = syn::parse_quote!(fn callable_harness());
    let harness: syn::Path = syn::parse_quote!(rstest_bdd_harness_tokio::TokioHarness);
    let output = Case {
        sig: &sig,
        is_callable: true,
        attribute_runtime: RuntimeMode::TokioCurrentThread,
        harness: Some(&harness),
        return_kind: ScenarioReturnKind::Unit,
    }
    .render();

    assert!(
        !output.contains("rstest :: rstest") && !output.contains("tokio :: test"),
        "the empty list must override the harness's inferred test attribute: {output}"
    );
    assert!(
        output.contains("ScenarioRunRequest"),
        "the selected harness must still delegate the scenario: {output}"
    );
}

#[test]
fn callable_emission_keeps_fallible_gpui_errors_unadapted() {
    let sig: syn::Signature = syn::parse_quote!(fn callable_fallible() -> Result<(), &'static str>);
    let harness: syn::Path = syn::parse_quote!(rstest_bdd_harness_gpui::GpuiHarness);
    let callable = Case {
        sig: &sig,
        is_callable: true,
        attribute_runtime: RuntimeMode::Sync,
        harness: Some(&harness),
        return_kind: ScenarioReturnKind::ResultUnit,
    }
    .render();

    assert!(
        callable.contains("fn callable_fallible () -> Result"),
        "a fallible callable must keep its Result signature: {callable}"
    );
    assert!(
        callable.contains("Err (__rstest_bdd_err)"),
        "a fallible callable must return the body error unchanged: {callable}"
    );
    assert!(
        !callable.contains("scenario returned an error"),
        "the GPUI return adaptation must not apply to callable emission: {callable}"
    );

    let ordinary = Case {
        sig: &sig,
        is_callable: false,
        attribute_runtime: RuntimeMode::Sync,
        harness: Some(&harness),
        return_kind: ScenarioReturnKind::ResultUnit,
    }
    .render();

    assert!(
        ordinary.contains("fn callable_fallible () {"),
        "ordinary GPUI emission must make the scenario function unit-returning: {ordinary}"
    );
    assert!(
        ordinary.contains("scenario returned an error"),
        "ordinary GPUI emission must emit the fixed panic message: {ordinary}"
    );
}
