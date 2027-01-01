//! Name-binding tests for the shared display-name literal.
//!
//! A regular scenario binds its declaration title, while an outline selects a
//! rendered title from generated literals by the hidden case index. The per-row
//! titles travel in the same `CaseMetadata` array as the tags and skip policy,
//! so these tests build their cases through that type.

use super::super::{
    CaseMetadata,
    ScenarioLiteralsInput,
    create_scenario_literals,
    literals::generate_scenario_name_binding,
};

/// Build one outline case carrying `display_name` and no tags.
fn case(display_name: &str) -> CaseMetadata {
    CaseMetadata {
        tags: Vec::new(),
        allow_skipped: false,
        display_name: display_name.to_owned(),
    }
}

#[test]
fn regular_name_binding_uses_the_declaration_title() {
    let feature_path = crate::codegen::scenario::FeaturePath::new("feature.feature".to_owned());
    let scenario_name = crate::codegen::scenario::ScenarioName::new("Whole expansion".to_owned());
    let literals = create_scenario_literals(ScenarioLiteralsInput {
        feature_path: &feature_path,
        scenario_name: &scenario_name,
        scenario_line: 1,
        allow_skipped: false,
        tags: &[],
        cases: None,
    });

    let binding = generate_scenario_name_binding(&literals).to_string();

    assert!(
        binding.contains("let __rstest_bdd_scenario_name"),
        "the runtime must expose the shared local binding: {binding}"
    );
    assert!(
        binding.contains("Whole expansion"),
        "a regular scenario binds the declaration title: {binding}"
    );
    assert!(
        !binding.contains("__RSTEST_BDD_SCENARIO_NAMES"),
        "a regular scenario needs no per-row name array: {binding}"
    );
}

#[test]
fn outline_name_binding_indexes_rendered_literals() {
    let feature_path = crate::codegen::scenario::FeaturePath::new("feature.feature".to_owned());
    let scenario_name =
        crate::codegen::scenario::ScenarioName::new("Accept the <plan> plan".to_owned());
    let cases = [case("Accept the basic plan"), case("Accept the pro plan")];
    let literals = create_scenario_literals(ScenarioLiteralsInput {
        feature_path: &feature_path,
        scenario_name: &scenario_name,
        scenario_line: 1,
        allow_skipped: false,
        tags: &[],
        cases: Some(&cases),
    });

    let binding = generate_scenario_name_binding(&literals).to_string();

    assert!(
        binding.contains("__RSTEST_BDD_SCENARIO_NAMES"),
        "an outline must emit the per-row name array: {binding}"
    );
    assert!(
        binding.contains("Accept the basic plan") && binding.contains("Accept the pro plan"),
        "the array must carry every rendered name: {binding}"
    );
    assert!(
        binding.contains("__rstest_bdd_case_idx"),
        "the binding must select the retained row by case index: {binding}"
    );
    assert!(
        !binding.contains("<plan>"),
        "the template must never be selected at runtime: {binding}"
    );
}

#[test]
fn placeholder_free_outline_binds_the_declaration_title_without_an_array() {
    let feature_path = crate::codegen::scenario::FeaturePath::new("feature.feature".to_owned());
    let scenario_name = crate::codegen::scenario::ScenarioName::new("Plain outline".to_owned());
    // Every row renders the declaration title unchanged, so no per-row array is
    // needed; the binding uses the declaration literal directly.
    let cases = [case("Plain outline"), case("Plain outline")];
    let literals = create_scenario_literals(ScenarioLiteralsInput {
        feature_path: &feature_path,
        scenario_name: &scenario_name,
        scenario_line: 1,
        allow_skipped: false,
        tags: &[],
        cases: Some(&cases),
    });

    let binding = generate_scenario_name_binding(&literals).to_string();

    assert!(
        binding.contains("let __rstest_bdd_scenario_name"),
        "the shared local binding must still be emitted: {binding}"
    );
    assert!(
        binding.contains("Plain outline"),
        "the declaration title must reach the runtime: {binding}"
    );
    assert!(
        !binding.contains("__RSTEST_BDD_SCENARIO_NAMES"),
        "a placeholder-free outline needs no per-row name array: {binding}"
    );
}
