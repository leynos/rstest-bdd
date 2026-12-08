//! Borrowed flattened view over feature-level and rule-owned scenarios.
//!
//! `gherkin` stores scenarios declared under a `Rule:` in `Feature::rules`, so
//! enumerating only `Feature::scenarios` silently drops those cases. The macros
//! select cases through this view instead. It borrows the parsed abstract
//! syntax tree (AST): ownership is never moved or duplicated, and every
//! feature-level scenario keeps its original index because feature-level cases
//! are yielded first.
//!
//! # Ordering contract
//!
//! `iter_scenarios` yields `feature.scenarios` in source order, then each
//! rule's scenarios in rule and source order. Appending rule-owned cases keeps
//! existing `index = N` selections pointing at the same feature-level cases.

use gherkin::{Feature, Rule, Scenario, Step};

use crate::parsing::tags::extend_tag_set;

/// A scenario paired with the `Rule:` that owns it, if any.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ScenarioEntry<'a> {
    /// Feature that owns the scenario or its rule.
    feature: &'a Feature,
    /// The selected scenario.
    scenario: &'a Scenario,
    /// Rule that declares the scenario, or `None` for a feature-level case.
    rule: Option<&'a Rule>,
}

impl<'a> ScenarioEntry<'a> {
    /// Borrow the parsed scenario itself.
    pub(crate) fn scenario(self) -> &'a Scenario { self.scenario }

    /// Return the owning rule's name, or `None` for a feature-level scenario.
    pub(crate) fn rule_name(self) -> Option<&'a str> { self.rule.map(|rule| rule.name.as_str()) }

    /// Background steps executed before this scenario's own steps.
    ///
    /// The feature background runs first, then the owning rule's background
    /// (if any). Feature-level scenarios therefore never see rule background
    /// steps.
    pub(crate) fn background_steps(self) -> impl Iterator<Item = &'a Step> + 'a {
        let feature_steps = self
            .feature
            .background
            .as_ref()
            .into_iter()
            .flat_map(|background| background.steps.iter());
        let rule_steps = self
            .rule
            .and_then(|rule| rule.background.as_ref())
            .into_iter()
            .flat_map(|background| background.steps.iter());
        feature_steps.chain(rule_steps)
    }

    /// Effective tags: feature tags, then owning rule tags, then scenario tags.
    ///
    /// Duplicates are removed while preserving the first occurrence, so a tag
    /// inherited from several containers appears once in the documented order.
    pub(crate) fn base_tags(self) -> Vec<String> {
        let mut tags = Vec::new();
        extend_tag_set(&mut tags, &self.feature.tags);
        if let Some(rule) = self.rule {
            extend_tag_set(&mut tags, &rule.tags);
        }
        extend_tag_set(&mut tags, &self.scenario.tags);
        tags
    }
}

/// Iterate every selectable scenario in the documented selection order.
pub(crate) fn iter_scenarios(feature: &Feature) -> impl Iterator<Item = ScenarioEntry<'_>> {
    let feature_level = feature.scenarios.iter().map(move |scenario| ScenarioEntry {
        feature,
        scenario,
        rule: None,
    });
    let rule_owned = feature.rules.iter().flat_map(move |rule| {
        rule.scenarios.iter().map(move |scenario| ScenarioEntry {
            feature,
            scenario,
            rule: Some(rule),
        })
    });
    feature_level.chain(rule_owned)
}

/// Borrow the scenario at the flattened index, if it exists.
pub(crate) fn scenario_at(feature: &Feature, index: usize) -> Option<ScenarioEntry<'_>> {
    iter_scenarios(feature).nth(index)
}

/// Count every selectable scenario, including rule-owned cases.
pub(crate) fn scenario_count(feature: &Feature) -> usize {
    feature.scenarios.len()
        + feature
            .rules
            .iter()
            .map(|rule| rule.scenarios.len())
            .sum::<usize>()
}

#[cfg(test)]
mod tests {
    //! Unit tests for the flattened scenario view.

    use gherkin::{Feature, GherkinEnv};
    use rstest::rstest;

    use super::{iter_scenarios, scenario_at, scenario_count};

    const MIXED: &str = concat!(
        "@feature\n",
        "Feature: invoices\n",
        "  Background:\n",
        "    Given an open ledger\n",
        "\n",
        "  Scenario: feature case\n",
        "    When the invoice is paid\n",
        "\n",
        "  @rule-a\n",
        "  Rule: late fees\n",
        "    Background:\n",
        "      Given a late invoice\n",
        "\n",
        "    @scenario-a\n",
        "    Scenario: rule case\n",
        "      Then a late fee is charged\n",
        "\n",
        "  Rule: discounts\n",
        "    Scenario: second rule case\n",
        "      Then a discount is applied\n",
    );

    fn parse(source: &str) -> Result<Feature, gherkin::ParseError> {
        Feature::parse(source, GherkinEnv::default())
    }

    #[test]
    fn counts_feature_level_and_rule_owned_cases() {
        let feature = parse(MIXED).expect("test fixture should parse");
        assert_eq!(
            scenario_count(&feature),
            3,
            "feature-level and both rule scenarios must be counted",
        );
    }

    #[rstest]
    #[case(0, Some("feature case"), None)]
    #[case(1, Some("rule case"), Some("late fees"))]
    #[case(2, Some("second rule case"), Some("discounts"))]
    #[case(3, None, None)]
    fn yields_cases_in_flattened_order(
        #[case] index: usize,
        #[case] expected_name: Option<&str>,
        #[case] expected_rule: Option<&str>,
    ) {
        let feature = parse(MIXED).expect("test fixture should parse");
        let entry = scenario_at(&feature, index);
        assert_eq!(
            entry.map(|entry| (entry.scenario().name.as_str(), entry.rule_name())),
            expected_name.map(|name| (name, expected_rule)),
            "flattened entry at index {index} should match the documented order",
        );
    }

    #[test]
    fn feature_level_case_keeps_only_the_feature_background() {
        let feature = parse(MIXED).expect("test fixture should parse");
        let Some(entry) = scenario_at(&feature, 0) else {
            panic!("feature-level case should exist");
        };
        let steps: Vec<&str> = entry
            .background_steps()
            .map(|step| step.value.as_str())
            .collect();
        assert_eq!(
            steps,
            vec!["an open ledger"],
            "feature-level case must not inherit the rule background",
        );
    }

    #[test]
    fn rule_case_runs_feature_then_rule_background() {
        let feature = parse(MIXED).expect("test fixture should parse");
        let Some(entry) = scenario_at(&feature, 1) else {
            panic!("rule-owned case should exist");
        };
        let steps: Vec<&str> = entry
            .background_steps()
            .map(|step| step.value.as_str())
            .collect();
        assert_eq!(
            steps,
            vec!["an open ledger", "a late invoice"],
            "rule-owned case must run the feature background then the rule background",
        );
    }

    #[test]
    fn rule_case_tags_follow_feature_rule_scenario_order() {
        let feature = parse(MIXED).expect("test fixture should parse");
        let Some(entry) = scenario_at(&feature, 1) else {
            panic!("rule-owned case should exist");
        };
        assert_eq!(
            entry.base_tags(),
            vec!["@feature", "@rule-a", "@scenario-a"],
            "effective tags must be feature, rule, then scenario tags",
        );
    }

    #[test]
    fn feature_level_case_does_not_inherit_rule_tags() {
        let feature = parse(MIXED).expect("test fixture should parse");
        let Some(entry) = scenario_at(&feature, 0) else {
            panic!("feature-level case should exist");
        };
        assert_eq!(
            entry.base_tags(),
            vec!["@feature"],
            "feature-level case must not inherit rule tags",
        );
    }

    #[test]
    fn iterates_every_case_once() {
        let feature = parse(MIXED).expect("test fixture should parse");
        let names: Vec<&str> = iter_scenarios(&feature)
            .map(|entry| entry.scenario().name.as_str())
            .collect();
        assert_eq!(
            names,
            vec!["feature case", "rule case", "second rule case"],
            "each case must be yielded exactly once",
        );
    }
}
