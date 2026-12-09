Feature: Duplicate names
  Background:
    Given the journal contains "feature"

  Rule: Late payments
    Background:
      Given I append "late-rule" to the journal

    Scenario: Shared name
      Then the journal contains exactly "feature,late-rule"

  Rule: Early payments
    Background:
      Given I append "early-rule" to the journal

    Scenario: Shared name
      Then the journal contains exactly "feature,early-rule"