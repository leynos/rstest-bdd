Feature: Rule tag filtering
  Scenario: Untagged feature case
    When the untagged feature case runs
    Then the execution log is "unexpected: untagged feature case"

  @rule-tag
  Rule: Tagged rule
    Scenario: Tagged rule case
      When the scenario step ran
      Then the execution log is "scenario"