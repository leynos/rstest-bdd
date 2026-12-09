Feature: Rule without background
  Background:
    Given the journal contains "feature"

  Rule: Plain rule
    Scenario: Rule without background case
      When I append "scenario" to the journal
      Then the journal contains exactly "feature,scenario"