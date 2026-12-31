Feature: Step pattern pairing

  Scenario: Scalar, repeated and structured placeholders
    Given explicit 5 binding
    And the red apple
    And the green pear
    When with 2 and red
    Then the count is 7 and 7

  Scenario: Docstring and table arguments
    Given the docstring step:
      """text/plain
      a note
      """
    And the table step:
      | one |

  Scenario: Inferred name matches
    Given user logs in
