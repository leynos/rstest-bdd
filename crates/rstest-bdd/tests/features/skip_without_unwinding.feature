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