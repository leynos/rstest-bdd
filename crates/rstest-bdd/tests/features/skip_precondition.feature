Feature: Skipping from a precondition

  Scenario: precondition skip fails when disallowed
    Given a precondition gate is closed

  @allow_skipped
  Scenario: precondition skip is allowed
    Given a precondition gate is closed

  Scenario: returned skip fails when disallowed
    Given a step returns a skip