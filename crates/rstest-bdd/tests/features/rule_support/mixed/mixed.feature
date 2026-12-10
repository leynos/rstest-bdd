@feature-tag
Feature: Rule mixed support
  Background:
    Given the feature background ran

  @direct-tag
  Scenario: Shared case
    When the scenario step ran
    Then the execution log is "feature,scenario"

  @rule-tag
  Rule: Rule-owned cases
    Background:
      Given the rule background ran

    @rule-case-tag
    Scenario: Shared case
      When the scenario step ran
      Then the execution log is "feature,rule,scenario"

    @outline-tag
    Scenario Outline: Shared case
      When the scenario step ran with <value>
      Then the execution log is "feature,rule,outline"

      Examples:
        | value |
        | one   |
        | two   |