Feature: Background failures

  Background:
    Given the feature background ran

  Rule: failing rule
    Background:
      Given the rule background fails
      Then a trailing background step must not run

    Scenario: rule background failure
      Then a trailing scenario step must not run