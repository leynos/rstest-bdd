Feature: Feature background skip

  Background:
    Given the feature background skips
    Then a trailing background step must not run

  Rule: late payments
    Background:
      Given the late rule background must not run

    Scenario: feature background skip
      Then a trailing scenario step must not run