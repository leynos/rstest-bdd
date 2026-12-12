Feature: Skipping without unwinding

  @allow_skipped
  Scenario: precondition skips the scenario
    Given a step that must never run

  Scenario: precondition passes
    Given a step that records execution

  @allow_skipped
  Scenario: a step returns a skip
    Given a step returns a skip on demand

  @allow_skipped
  Scenario: a hinted step returns a skip
    Given a hinted step returns a skip

  @allow_skipped
  Scenario Outline: an outline precondition skips every row
    Given an unreachable outline step for <row>

    Examples:
      | row |
      | 1   |
      | 2   |

  Scenario: an untagged precondition skip stops the scenario
    Given a step that records execution

  Scenario: an untagged returned skip stops later steps
    Given a step returns a skip on demand
    And a step that records execution