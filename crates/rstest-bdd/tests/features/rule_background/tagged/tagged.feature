@feature-tag
Feature: Rule tag filtering
  Background:
    Given the journal contains "feature"

  Scenario: Untagged feature case
    Given the untagged feature case runs

  @late
  Rule: Late payments
    Background:
      Given I append "late-rule" to the journal

    Scenario: Late rule case
      Then the journal contains exactly "feature,late-rule"

  @early
  Rule: Early payments
    Background:
      Given I append "early-rule" to the journal

    Scenario: Early rule case
      Given the excluded case must not run
      Then the journal contains exactly "feature,early-rule"