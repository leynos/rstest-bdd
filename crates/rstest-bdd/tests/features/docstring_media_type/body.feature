Feature: DocString media types
  Background:
    Given the bare body
      """
      {
        "id": 7
      }
      """

  Scenario: Only the body reaches the step
    Then the body is unchanged
      """json
      {
        "id": 7
      }
      """
    And the body is unchanged
      ```application/json; charset=utf-8
      {
        "id": 7
      }
      ```
    And the inline content is literal
      """json"""
    And the inline content is literal
      ```json```
