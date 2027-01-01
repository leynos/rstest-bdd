Feature: Cancelling an awaited scenario

  @async
  Scenario: Cancellation during a suspending step records nothing
    Given an awaited scenario cancellation probe is armed
    When an async step suspends forever
    Then the cancellation probe reports it was reached

  @async
  Scenario: Cancellation in the user body records nothing
    Given an awaited scenario cancellation probe is armed
    Then the cancellation probe reports it was reached

  @async
  Scenario: An uncancelled awaited scenario records its pass
    Given an awaited scenario cancellation probe is armed
    Then the cancellation probe reports it was reached
