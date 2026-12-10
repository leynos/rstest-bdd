//! Scenario-outline diagnostic scoping cases.

use super::*;

#[rstest]
fn multiple_examples_tables_validated_independently(scenario_builder: ScenarioBuilder) {
    // Each Examples table should be validated independently
    let diagnostics = setup_and_compute_diagnostics(
        scenario_builder,
        concat!(
            "Feature: test\n",
            "  Scenario Outline: outline\n",
            "    Given I have <count> items\n",
            "    Examples: complete\n",
            "      | count |\n",
            "      | 5     |\n",
            "    Examples: missing column\n",
            "      | other |\n",
            "      | x     |\n",
        ),
    );
    // Second table has both: missing 'count' and surplus 'other'
    assert_eq!(
        diagnostics.len(),
        2,
        "second Examples table should produce diagnostics"
    );
}

#[rstest]
fn outline_inside_rule_validates_columns(scenario_builder: ScenarioBuilder) {
    // Scenario Outlines inside Rules should be validated
    let diagnostics = setup_and_compute_diagnostics(
        scenario_builder,
        concat!(
            "Feature: test\n",
            "  Rule: business rule\n",
            "    Scenario Outline: outline in rule\n",
            "      Given the system has <count> items\n",
            "      Examples:\n",
            "        | other |\n",
            "        | 5     |\n",
        ),
    );
    // Missing 'count' and surplus 'other'
    assert_eq!(
        diagnostics.len(),
        2,
        "outline inside Rule should produce diagnostics"
    );
    assert!(
        diagnostics.iter().any(|d| d.message.contains("count")),
        "should report missing 'count' column"
    );
    assert!(
        diagnostics.iter().any(|d| d.message.contains("other")),
        "should report surplus 'other' column"
    );
}

#[rstest]
fn multiple_outlines_diagnostics_scoped_correctly(scenario_builder: ScenarioBuilder) {
    // Multiple outlines - diagnostics should not leak between them
    let diagnostics = setup_and_compute_diagnostics(
        scenario_builder,
        concat!(
            "Feature: test\n",
            "  Scenario Outline: first outline\n",
            "    Given the system has <alpha> items\n",
            "    Examples:\n",
            "      | alpha |\n",
            "      | 1     |\n",
            "  Scenario Outline: second outline\n",
            "    Given the system has <beta> items\n",
            "    Examples:\n",
            "      | gamma |\n",
            "      | 2     |\n",
        ),
    );
    // First outline is correct, second has missing 'beta' and surplus 'gamma'
    assert_eq!(
        diagnostics.len(),
        2,
        "only second outline should produce diagnostics"
    );
    // Ensure diagnostics relate to second outline, not first
    assert!(
        diagnostics.iter().any(|d| d.message.contains("beta")),
        "should report missing 'beta' from second outline"
    );
    assert!(
        diagnostics.iter().any(|d| d.message.contains("gamma")),
        "should report surplus 'gamma' from second outline"
    );
    assert!(
        !diagnostics.iter().any(|d| d.message.contains("alpha")),
        "first outline's column 'alpha' should not appear in diagnostics"
    );
}

#[rstest]
#[case::feature_background(
    // Placeholders in feature Background should be validated against Examples
    concat!(
        "Feature: test\n",
        "  Background:\n",
        "    Given the environment is <env>\n",
        "  Scenario Outline: outline\n",
        "    Given the system has <count> items\n",
        "    Examples:\n",
        "      | count |\n",
        "      | 5     |\n",
    ),
    "env",
    "feature background placeholder without matching column should produce diagnostic",
)]
#[case::rule_background(
    // Placeholders in Rule Background should be validated against Examples
    concat!(
        "Feature: test\n",
        "  Rule: business rule\n",
        "    Background:\n",
        "      Given the context is <context>\n",
        "    Scenario Outline: outline in rule\n",
        "      Given the system has <count> items\n",
        "      Examples:\n",
        "        | count |\n",
        "        | 5     |\n",
    ),
    "context",
    "rule background placeholder without matching column should produce diagnostic",
)]
fn background_placeholder_requires_column(
    scenario_builder: ScenarioBuilder,
    #[case] feature_content: &str,
    #[case] missing_placeholder: &str,
    #[case] assertion_message: &str,
) {
    let diagnostics = setup_and_compute_diagnostics(scenario_builder, feature_content);
    assert_eq!(diagnostics.len(), 1, "{assertion_message}");
    assert!(
        diagnostics
            .iter()
            .any(|d| d.message.contains(missing_placeholder)),
        "diagnostic should mention missing '{missing_placeholder}' column"
    );
}
