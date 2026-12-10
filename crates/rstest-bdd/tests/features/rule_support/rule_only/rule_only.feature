Feature: Rule only
  Rule: late fees
    Scenario: Rule-only case
      When the rule-only selection case ran
      Then the execution log is "rule-only"