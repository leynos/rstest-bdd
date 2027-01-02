Feature: Attributed docstrings
  Scenario: Annotated docstrings reach the owned binding
    Given the owned docstring is captured with the json fence
      """application/json
      {"id": 7}
      """
    And the owned docstring is captured with the backtick fence
      ```text/plain
      hello
      ```
    And the owned docstring is captured with an unrecognized annotation
      """x-custom/thing; version=2
      body
      """
    Then the captured docstrings carry their content, annotations, and locations

  Scenario: A decoder receives the annotated docstring
    Given the decoded payload is received
      """json
      {"id": 7}
      """
    Then the decoded payload recorded the id 7
