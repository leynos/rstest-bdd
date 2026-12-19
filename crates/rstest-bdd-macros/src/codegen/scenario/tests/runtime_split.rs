//! Tests covering the `ScenarioConfig` execution-runtime split.

use super::{
    FeaturePath,
    RuntimeMode,
    ScenarioConfig,
    ScenarioName,
    ScenarioReturnKind,
    TestAttrPolicy,
    blank,
    generate_scenario_code,
    generate_test_attrs,
};

#[test]
fn scenario_config_keeps_attribute_runtime_separate_from_execution_runtime() {
    let attrs: Vec<syn::Attribute> = Vec::new();
    let vis: syn::Visibility = syn::parse_quote!();
    let sig: syn::Signature = syn::parse_quote!(async fn split_runtime_test());
    let block: syn::Block = syn::parse_quote!({});
    let tags: Vec<String> = Vec::new();
    let config = ScenarioConfig {
        attrs: &attrs,
        vis: &vis,
        sig: &sig,
        block: &block,
        feature_path: FeaturePath::new("tests/features/runtime_split.feature".to_owned()),
        scenario_name: ScenarioName::new("attribute runtime split".to_owned()),
        rule_name: None,
        steps: vec![blank()],
        step_lines: vec![Some(1)],
        examples: None,
        line: 1,
        tags: &tags,
        allow_skipped: crate::codegen::scenario::scenario_allows_skip(&tags),
        runtime: RuntimeMode::TokioCurrentThread,
        attribute_runtime: RuntimeMode::Sync,
        return_kind: ScenarioReturnKind::Unit,
        harness: None,
        attributes: None,
        skip_unless: None,
        is_callable: false,
        resolutions: None,
        fallback_diagnostics: None,
        scope: quote::quote!(::rstest_bdd::StepScope::global()),
    };

    let attrs = generate_test_attrs(
        config.attrs,
        &TestAttrPolicy {
            runtime: config.attribute_runtime,
            harness: config.harness,
            attributes: config.attributes,
        },
        config.runtime.is_async(),
    );
    let output = attrs.to_string();

    assert!(
        config.runtime.is_async(),
        "expected execution runtime to keep async generation enabled"
    );
    assert!(
        output.contains("rstest :: rstest"),
        "expected generated attributes to include rstest::rstest, got: {output}"
    );
    assert!(
        !output.contains("tokio :: test"),
        "expected generated attributes to follow attribute_runtime instead of execution runtime, got: {output}"
    );
}

/// Generate code from the diagnostics and resolution an expansion boundary
/// owns for an aliased first-party adapter path.
fn aliased_harness_scenario_output() -> String {
    let attrs = Vec::new();
    let vis: syn::Visibility = syn::parse_quote!();
    let sig: syn::Signature = syn::parse_quote!(fn aliased_harness());
    let block: syn::Block = syn::parse_quote!({});
    let tags = Vec::new();
    let harness: syn::Path = syn::parse_quote!(alias::rstest_bdd_harness_tokio::TokioHarness);
    let resolutions =
        crate::codegen::SharedPolicyDiagnostics::for_scenario(crate::codegen::ScenarioRequest {
            harness: Some(&harness),
            attributes: None,
            facts: scenario_facts(),
        });
    let fallback_diagnostics = resolutions.warning_tokens();
    let config = ScenarioConfig {
        attrs: &attrs,
        vis: &vis,
        sig: &sig,
        block: &block,
        feature_path: FeaturePath::new("tests/features/aliased.feature".to_owned()),
        scenario_name: ScenarioName::new("aliased harness".to_owned()),
        rule_name: None,
        steps: vec![blank()],
        step_lines: vec![Some(1)],
        examples: None,
        line: 1,
        tags: &tags,
        allow_skipped: crate::codegen::scenario::scenario_allows_skip(&tags),
        runtime: RuntimeMode::Sync,
        attribute_runtime: RuntimeMode::Sync,
        return_kind: ScenarioReturnKind::Unit,
        harness: Some(&harness),
        attributes: None,
        skip_unless: None,
        is_callable: false,
        resolutions: Some(&resolutions),
        fallback_diagnostics: Some(&fallback_diagnostics),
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

/// Code generation may resolve adapter paths as a pure query for direct tests;
/// only macro boundaries are permitted to add fallback diagnostics.
#[cfg(not(rstest_bdd_nightly))]
#[test]
fn local_adapter_resolution_does_not_emit_stable_fallback_diagnostics() {
    let attrs = Vec::new();
    let vis: syn::Visibility = syn::parse_quote!();
    let sig: syn::Signature = syn::parse_quote!(fn pure_adapter_resolution());
    let block: syn::Block = syn::parse_quote!({});
    let tags = Vec::new();
    let harness: syn::Path = syn::parse_quote!(alias::rstest_bdd_harness_tokio::TokioHarness);
    let config = ScenarioConfig {
        attrs: &attrs,
        vis: &vis,
        sig: &sig,
        block: &block,
        feature_path: FeaturePath::new("tests/features/aliased.feature".to_owned()),
        scenario_name: ScenarioName::new("pure adapter resolution".to_owned()),
        rule_name: None,
        steps: vec![blank()],
        step_lines: vec![Some(1)],
        examples: None,
        line: 1,
        tags: &tags,
        allow_skipped: crate::codegen::scenario::scenario_allows_skip(&tags),
        runtime: RuntimeMode::Sync,
        attribute_runtime: RuntimeMode::Sync,
        return_kind: ScenarioReturnKind::Unit,
        harness: Some(&harness),
        attributes: None,
        skip_unless: None,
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
        !output.contains("struct RstestBdd"),
        "pure local resolution must not emit a fallback diagnostic: {output}"
    );
}
/// Stable toolchains cannot emit procedural-macro warnings, so the fallback
/// guidance rides along as a generated `#[deprecated]` marker item.
#[cfg(not(rstest_bdd_nightly))]
#[test]
fn aliased_harness_scenario_emits_one_stable_fallback_diagnostic() {
    let output = aliased_harness_scenario_output();

    assert_eq!(
        output.matches("struct RstestBdd").count(),
        1,
        "fallback diagnostic marker should be emitted once: {output}"
    );
}

/// Nightly routes the same guidance through `proc_macro::Diagnostic`, so the
/// generated tokens must stay free of the stable marker. Asserting its absence
/// keeps the two emission paths mutually exclusive rather than additive.
#[cfg(rstest_bdd_nightly)]
#[test]
fn aliased_harness_scenario_omits_stable_fallback_marker_on_nightly() {
    let output = aliased_harness_scenario_output();

    assert_eq!(
        output.matches("struct RstestBdd").count(),
        0,
        "nightly emits a native diagnostic instead of the marker: {output}"
    );
}

/// Diagnostic facts for a test scenario with no user attributes.
fn scenario_facts() -> crate::codegen::ScenarioFacts {
    crate::codegen::ScenarioFacts {
        is_async: false,
        attributes: crate::codegen::UserAttributes::default(),
    }
}
