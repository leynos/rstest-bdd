Feature: Literal angle-bracket text

  Scenario Outline: Uses undeclared angle brackets
    Given step with <undefined>

    Examples:
      | valid |
      | value |