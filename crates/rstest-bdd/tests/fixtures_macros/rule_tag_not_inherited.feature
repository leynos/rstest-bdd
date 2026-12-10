@feature-tag
Feature: Rule tags

  @direct-tag
  Scenario: Direct case
    Given a precondition

  @rule-tag
  Rule: Nested
    Scenario: Rule case
      Given a precondition