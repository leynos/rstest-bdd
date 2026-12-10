//! Expansion tests for rule-owned scenarios in the `scenarios!` macro.
//!
//! These live beside the general expansion tests to keep both files within
//! the repository's module-size limit. They assert the generated identifiers,
//! which is where rule ownership becomes observable before runtime.

use cap_std::{ambient_authority, fs::Dir};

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
    let dir = fixture_dir(temp.path())?;
    dir.write(
        "rule_only.feature",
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

/// Select one generated test function from the expanded token text.
///
/// Token rendering separates functions with ` fn `, so splitting on that
/// delimiter yields one segment per function without string indexing.
fn generated_function<'a>(tokens: &'a str, name: &str) -> &'a str {
    let prefix = format!("{name} (");
    let Some(segment) = tokens
        .split(" fn ")
        .find(|segment| segment.starts_with(&prefix))
    else {
        panic!("generated function {name} not found in: {tokens}");
    };
    segment
}

#[test]
fn feature_level_names_are_reserved_across_files() -> Result<(), String> {
    // `billing.feature` sorts first and its rule-owned `Late / Pay` would
    // otherwise claim `billing_late_pay`, suffixing the feature-level `Pay`
    // in `billing_late.feature`.
    let temp =
        tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).map_err(|error| error.to_string())?;
    let dir = fixture_dir(temp.path())?;
    dir.write(
        "billing.feature",
        "Feature: Billing\nRule: Late\n  Scenario: Pay\n",
    )
    .map_err(|error| error.to_string())?;
    dir.write(
        "billing_late.feature",
        "Feature: Billing late\nScenario: Pay\n",
    )
    .map_err(|error| error.to_string())?;
    let tokens = expand_scenarios_tokens(scenarios_args(temp.path())).to_string();

    let feature_level = generated_function(&tokens, "billing_late_pay");
    assert!(
        feature_level.contains("billing_late.feature"),
        "the feature-level case must keep its unsuffixed name: {feature_level}"
    );
    let rule_owned = generated_function(&tokens, "billing_late_pay_1");
    assert!(
        rule_owned.contains("billing.feature"),
        "the rule-owned case must take the suffix: {rule_owned}"
    );
    assert!(
        !tokens.contains("fn billing_late_pay_2 ("),
        "each case must be generated exactly once: {tokens}"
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

/// Open the temporary fixture directory through a capability.
fn fixture_dir(path: &std::path::Path) -> Result<Dir, String> {
    Dir::open_ambient_dir(path, ambient_authority()).map_err(|error| error.to_string())
}
