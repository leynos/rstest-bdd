//! Expansion tests for rule-owned scenarios in the `scenarios!` macro.
//!
//! These live beside the general expansion tests to keep both files within
//! the repository's module-size limit. They assert the generated identifiers,
//! which is where rule ownership becomes observable before runtime.

use super::{
    expand_scenarios_tokens,
    expansion_tests::{scenarios_args, write_feature},
};

#[test]
fn expand_scenarios_qualifies_rule_owned_test_names() -> Result<(), String> {
    // The `gherkin` parser treats a `Rule:` line directly after a step-less
    // scenario as that scenario's description, so each ownership shape gets
    // its own feature file in the scanned directory.
    let (temp, _) = write_feature(concat!("Feature: Example\n", "Scenario: shared case\n",))
        .map_err(|error| error.to_string())?;
    std::fs::write(
        temp.path().join("rule_only.feature"),
        concat!(
            "Feature: Rule only\n",
            "Rule: rule-owned cases\n",
            "  Scenario: shared case\n",
        ),
    )
    .map_err(|error| error.to_string())?;
    let tokens = expand_scenarios_tokens(scenarios_args(temp.path())).to_string();

    assert!(
        tokens.contains("fn example_shared_case"),
        "feature-level test keeps its unqualified name: {tokens}"
    );
    assert!(
        tokens.contains("fn rule_only_rule_owned_cases_shared_case"),
        "rule-owned test is qualified by the rule name: {tokens}"
    );
    assert!(
        !tokens.contains("fn rule_only_rule_owned_cases_shared_case_1"),
        "the rule-owned test must be generated exactly once: {tokens}"
    );
    assert!(
        !tokens.contains("compile_error"),
        "shared display names must not produce a compile error: {tokens}"
    );
    Ok(())
}

#[test]
fn expand_scenarios_generates_a_rule_only_feature() -> Result<(), String> {
    let (temp, _) = write_feature(concat!(
        "Feature: Example\n",
        "Rule: late fees\n",
        "  Scenario: rule case\n",
    ))
    .map_err(|error| error.to_string())?;
    let tokens = expand_scenarios_tokens(scenarios_args(temp.path())).to_string();

    assert!(
        tokens.contains("fn example_late_fees_rule_case"),
        "a feature whose only scenario is rule-owned must still generate a test: {tokens}"
    );
    assert!(
        !tokens.contains("fn example_late_fees_rule_case_1"),
        "a rule-only feature must generate its case exactly once: {tokens}"
    );
    assert!(
        !tokens.contains("compile_error"),
        "rule-only features must expand without errors: {tokens}"
    );
    Ok(())
}
