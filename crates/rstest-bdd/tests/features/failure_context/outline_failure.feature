Feature: Failure context for outlines
  Rule: Outline failure rules
    Scenario Outline: Outline failure reports row and step source
      Given the failure-context fixture is ready
      And the value <value> is rejected
      Then a trailing failure-context step must not run

      Examples:
        | value |
        |       |
        | 42    |
