Feature: Rule background skip

  Rule: skipping rule
    Background:
      Given the rule background skips
      Then a trailing background step must not run

    Scenario: rule background skip
      Then a trailing scenario step must not run