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
    // Second table declares an unreferenced 'other' column; 'count' is literal
    assert_eq!(
        diagnostics.len(),
        1,
        "second Examples table should report its surplus column"
    );
    assert!(
        diagnostics.iter().any(|d| d.message.contains("other")),
        "should report surplus 'other' column"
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
    // '<count>' is literal; 'other' is a surplus column
    assert_eq!(
        diagnostics.len(),
        1,
        "outline inside Rule should report its surplus column"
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
    // First outline is correct; second has a surplus 'gamma' column and a
    // literal '<beta>' reference.
    assert_eq!(
        diagnostics.len(),
        1,
        "only second outline should report its surplus column"
    );
    // Ensure diagnostics relate to second outline, not first
    assert!(
        diagnostics.iter().any(|d| d.message.contains("gamma")),
        "should report surplus 'gamma' from second outline"
    );
    assert!(
        !diagnostics.iter().any(|d| d.message.contains("beta")),
        "'beta' is literal text and should not appear in diagnostics"
    );
    assert!(
        !diagnostics.iter().any(|d| d.message.contains("alpha")),
        "first outline's column 'alpha' should not appear in diagnostics"
    );
}

#[rstest]
#[case::feature_background(
    // An undeclared background reference is literal; 'count' is declared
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
    "feature background literal",
)]
#[case::rule_background(
    // An undeclared rule-background reference is literal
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
    "rule background literal",
)]
fn undeclared_background_placeholder_is_literal(
    scenario_builder: ScenarioBuilder,
    #[case] feature_content: &str,
    #[case] assertion_message: &str,
) {
    let diagnostics = setup_and_compute_diagnostics(scenario_builder, feature_content);
    assert!(
        diagnostics.is_empty(),
        "{assertion_message} should produce no diagnostics: {diagnostics:?}"
    );
}

#[rstest]
fn surplus_policy_is_distinct_from_the_value_emitted(scenario_builder: ScenarioBuilder) {
    // The title references `<title>` but the server only inspects step content,
    // so the declared `title` column is surplus there. The row also carries a
    // value that looks like a reference (`<count>`): that is a data value, not
    // a surplus column or an undeclared reference, so it adds no diagnostic.
    let diagnostics = setup_and_compute_diagnostics(
        scenario_builder,
        concat!(
            "Feature: test\n",
            "  Scenario Outline: outline <title>\n",
            "    Given I have <count> items\n",
            "    When I note <note>\n",
            "    Examples:\n",
            "      | count | note     | title |\n",
            "      | 5     | <count>  | hi    |\n",
        ),
    );
    assert_eq!(
        diagnostics.len(),
        1,
        "only the surplus `title` column should be reported: {diagnostics:?}"
    );
    let message = diagnostics.first().map_or_else(
        || panic!("the surplus diagnostic must exist: {diagnostics:?}"),
        |diagnostic| diagnostic.message.as_str(),
    );
    assert!(
        message.contains("title"),
        "the surplus column must be named: {message:?}"
    );
    assert!(
        !message.contains("note"),
        "a reference-looking value must not be reported as surplus or undeclared"
    );
}
