//! Scenario-outline column validation matrix.

use super::*;

/// Expected diagnostic outcome for one scenario-outline column case.
struct ExpectedDiagnostics<'a> {
    count: usize,
    fragment: Option<&'a str>,
    secondary_fragment: Option<&'a str>,
}

#[rstest]
#[case::undeclared_reference_is_literal(
    // <count> is not declared, so it is literal text rather than a missing column
    concat!(
        "Feature: test\n",
        "  Scenario Outline: outline\n",
        "    Given I have <count> <name> items\n",
        "    Examples:\n",
        "      | name |\n",
        "      | foo  |\n",
    ),
    ExpectedDiagnostics {
        count: 0,
        fragment: None,
        secondary_fragment: None,
    },
)]
#[case::xml_literal_with_declared_reference(
    // XML tags are literal; <label> is declared and referenced
    concat!(
        "Feature: test\n",
        "  Scenario Outline: outline\n",
        "    Given <message><item><label></item></message>\n",
        "    Examples:\n",
        "      | label  |\n",
        "      | apples |\n",
    ),
    ExpectedDiagnostics {
        count: 0,
        fragment: None,
        secondary_fragment: None,
    },
)]
#[case::surplus_column(
    // Examples has | unused | but steps don't reference it
    concat!(
        "Feature: test\n",
        "  Scenario Outline: outline\n",
        "    Given I have <count> items\n",
        "    Examples:\n",
        "      | count | unused |\n",
        "      | 5     | x      |\n",
    ),
    ExpectedDiagnostics {
        count: 1,
        fragment: Some("unused"),
        secondary_fragment: Some("not referenced"),
    },
)]
#[case::matched_columns(
    // All placeholders match Examples columns - no diagnostic
    concat!(
        "Feature: test\n",
        "  Scenario Outline: outline\n",
        "    Given I have <count> items\n",
        "    Examples:\n",
        "      | count |\n",
        "      | 5     |\n",
    ),
    ExpectedDiagnostics {
        count: 0,
        fragment: None,
        secondary_fragment: None,
    },
)]
#[case::multiple_matched_columns(
    // Multiple placeholders all match - no diagnostic
    concat!(
        "Feature: test\n",
        "  Scenario Outline: outline\n",
        "    Given I have <count> <type> items\n",
        "    When I add <more> items\n",
        "    Examples:\n",
        "      | count | type | more |\n",
        "      | 5     | red  | 3    |\n",
    ),
    ExpectedDiagnostics {
        count: 0,
        fragment: None,
        secondary_fragment: None,
    },
)]
#[case::undeclared_literal_and_surplus(
    // <count> is literal; | other | is genuinely surplus
    concat!(
        "Feature: test\n",
        "  Scenario Outline: outline\n",
        "    Given I have <count> items\n",
        "    Examples:\n",
        "      | other |\n",
        "      | value |\n",
    ),
    ExpectedDiagnostics {
        count: 1,
        fragment: Some("other"),
        secondary_fragment: Some("not referenced"),
    },
)]
fn scenario_outline_column_validation(
    scenario_builder: ScenarioBuilder,
    #[case] feature_content: &str,
    #[case] expected: ExpectedDiagnostics<'_>,
) {
    let diagnostics = setup_and_compute_diagnostics(scenario_builder, feature_content);
    let expected_count = expected.count;

    assert_eq!(
        diagnostics.len(),
        expected_count,
        "expected {expected_count} diagnostic(s), got {}: {:?}",
        diagnostics.len(),
        diagnostics.iter().map(|d| &d.message).collect::<Vec<_>>()
    );

    if let Some(fragment) = expected.fragment {
        let has_match = diagnostics.iter().any(|d| d.message.contains(fragment));
        assert!(
            has_match,
            "expected a diagnostic message containing '{fragment}'"
        );
    }

    if let Some(secondary) = expected.secondary_fragment {
        let has_match = diagnostics.iter().any(|d| d.message.contains(secondary));
        assert!(
            has_match,
            "expected a diagnostic message containing '{secondary}'"
        );
    }
}

/// Tests for scenarios that should produce no column diagnostics.
#[rstest]
#[case::regular_scenario(
    // Regular scenarios (not outlines) should produce no column diagnostics
    concat!(
        "Feature: test\n",
        "  Scenario: regular\n",
        "    Given a step\n",
    ),
)]
#[case::placeholder_in_docstring(
    // Placeholders in docstrings should also be matched against columns
    concat!(
        "Feature: test\n",
        "  Scenario Outline: outline\n",
        "    Given a message\n",
        "      \"\"\"\n",
        "      Hello <name>\n",
        "      \"\"\"\n",
        "    Examples:\n",
        "      | name  |\n",
        "      | World |\n",
    ),
)]
#[case::placeholder_in_table_cell(
    // Placeholders in data table cells should also be matched against columns
    concat!(
        "Feature: test\n",
        "  Scenario Outline: outline\n",
        "    Given a table\n",
        "      | key  | value   |\n",
        "      | item | <value> |\n",
        "    Examples:\n",
        "      | value |\n",
        "      | 42    |\n",
    ),
)]
#[case::empty_examples(
    // An Examples block without a table should not cause a crash
    concat!(
        "Feature: test\n",
        "  Scenario Outline: outline\n",
        "    Given the system has <value> items\n",
        "    Examples:\n",
    ),
)]
#[case::header_only_examples(
    // An Examples table with only a header row (no body rows) should not crash
    concat!(
        "Feature: test\n",
        "  Scenario Outline: outline\n",
        "    Given the system has <value> items\n",
        "    Examples:\n",
        "      | value |\n",
    ),
)]
#[case::background_placeholder_with_matching_column(
    // Background placeholder with matching column should not produce diagnostic
    concat!(
        "Feature: test\n",
        "  Background:\n",
        "    Given the environment is <env>\n",
        "  Scenario Outline: outline\n",
        "    Given the system has <count> items\n",
        "    Examples:\n",
        "      | env  | count |\n",
        "      | prod | 5     |\n",
    ),
)]
fn no_diagnostics_scenarios(scenario_builder: ScenarioBuilder, #[case] feature_content: &str) {
    let diagnostics = setup_and_compute_diagnostics(scenario_builder, feature_content);
    assert!(
        diagnostics.is_empty(),
        "expected no diagnostics, got: {diagnostics:?}"
    );
}
