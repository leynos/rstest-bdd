Feature: Harness-driven async steps match the native async path

  @allow_skipped
  Scenario: An async step skips after suspending
    Given the parity log is empty
    When an async step skips after suspending
    Then a later step records that it ran

  @allow_skipped
  Scenario: A skip after suspending is reported
    Given the parity log is empty
    When an async step skips after suspending
    Then a later step records that it ran

  Scenario: An async step panics after suspending
    Given the parity log is empty
    When an async step panics after suspending
    Then a later step records that it ran

  Scenario: An async step fails after suspending
    Given the parity log is empty
    When an async step fails after suspending
    Then a later step records that it ran

  Scenario: A mutable fixture is shared across suspended steps
    Given a parity counter at 1
    When an async step doubles the counter after suspending
    And an async step doubles the counter after suspending
    Then the parity counter is 4
