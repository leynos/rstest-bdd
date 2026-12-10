@feature-tag
Feature: Rule tags

  @direct-tag
  Scenario: Direct case
    Given a precondition

  @rule-tag
  Rule: Nested
    @rule-case-tag
    Scenario: Rule case
      Given a precondition