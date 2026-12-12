Feature: Skip policy matrix

  @allow_skipped
  Scenario: tagged precondition
    Given a matrix precondition step one
    And a matrix precondition step two

  Scenario: untagged precondition
    Given a matrix precondition step one
    And a matrix precondition step two

  @allow_skipped
  Scenario: tagged returned skip
    Given a matrix returned step one
    And a matrix returned skip step
    And a matrix returned step two

  Scenario: untagged returned skip
    Given a matrix returned step one
    And a matrix returned skip step
    And a matrix returned step two