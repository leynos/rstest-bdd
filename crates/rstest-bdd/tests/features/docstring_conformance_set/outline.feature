Feature: Scenarios macro attributed docstrings

  Background:
    Given the scenarios-macro background docstring is recorded
      ```text/x-set-background
      set-background
      ```

  @conformance
  Scenario Outline: Scenarios macro outline rows
    Given the scenarios-macro outline docstring is recorded
      """<fmt>
      body:<value>
      """
    Then the scenarios-macro docstring carries annotation "<fmt>" and body "body:<value>"
    Examples:
      | fmt  | value |
      | json | one   |
      | yaml | two   |
