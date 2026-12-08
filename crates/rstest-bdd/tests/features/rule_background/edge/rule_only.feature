Feature: Rule only
  Rule: Late payments
    Background:
      Given I append "late-rule" to the journal

    Scenario: Rule-only case
      Then the journal contains exactly "late-rule"