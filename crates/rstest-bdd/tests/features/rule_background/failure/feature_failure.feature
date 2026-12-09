Feature: Feature background failure

  Background:
    Given the feature background fails
    Then a trailing background step must not run

  Rule: late payments
    Background:
      Given the late rule background must not run

    Scenario: feature background failure
      Then a trailing scenario step must not run