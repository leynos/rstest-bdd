Feature: Rule selection
  Scenario: Feature first
    When the feature selection case ran
    Then the execution log is "feature-selection"

  Rule: second rule
    Scenario: Rule second
      When the rule selection case ran
      Then the execution log is "rule-selection"