//! Tests for generated scenario identifiers and name allocation.

use rstest::rstest;

use super::super::super::naming::{allocation_error_tokens, scenario_test_base_name};
use crate::utils::name_allocation::{NameAllocationError, ScenarioNameAllocator};

/// Case for the rule-aware generated-name table.
struct NameCase {
    /// Feature-file stem used in the name.
    stem: &'static str,
    /// Owning rule, when the scenario is rule-owned.
    rule: Option<&'static str>,
    /// Scenario title.
    scenario: &'static str,
    /// Expected generated identifier.
    expected: &'static str,
}

#[rstest]
#[case::outside_rule(NameCase {
    stem: "billing",
    rule: None,
    scenario: "Pay invoice",
    expected: "billing_pay_invoice",
})]
#[case::inside_rule(NameCase {
    stem: "billing",
    rule: Some("Late fees"),
    scenario: "Pay invoice",
    expected: "billing_late_fees_pay_invoice",
})]
#[case::shared_title_stays_distinct(NameCase {
    stem: "billing",
    rule: Some("Late fees"),
    scenario: "Shared case",
    expected: "billing_late_fees_shared_case",
})]
fn scenario_names_include_rule_when_present(#[case] case: NameCase) {
    assert_eq!(
        scenario_test_base_name(case.stem, case.rule, case.scenario),
        case.expected,
        "rule ownership must shape the generated name exactly once",
    );
}

#[test]
fn deduplicates_duplicate_titles() {
    let mut names = ScenarioNameAllocator::new();
    let first = names.allocate("dup_same_name").expect("first base is free");
    let second = names.allocate("dup_same_name").expect("suffix one is free");
    assert_eq!(
        first, "dup_same_name",
        "the first use must keep the base name",
    );
    assert_eq!(
        second, "dup_same_name_1",
        "the second use must receive the `_1` suffix",
    );
}

#[test]
fn allocation_error_tokens_render_the_exhaustion_diagnostic() {
    let error = NameAllocationError::Exhausted {
        stem: "same".to_owned(),
        last_suffix: usize::MAX,
    };
    let rendered = allocation_error_tokens(&error).to_string();
    assert!(
        rendered.contains("compile_error"),
        "exhaustion must surface as a compile error: {rendered}",
    );
    assert!(
        rendered.contains("name allocation exhausted for stem `same` at suffix")
            && rendered.contains("no free name remains in the eligible suffix range"),
        "the diagnostic must name the exhausted stem and suffix: {rendered}",
    );
}
