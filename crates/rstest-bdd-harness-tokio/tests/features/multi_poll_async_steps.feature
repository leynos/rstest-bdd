Feature: Multi-poll async steps under the Tokio harness

  Scenario: An async step that yields repeatedly runs to completion
    Given a world that records async progress
    When an async step yields 3 times
    Then the step was resumed 3 times

  Scenario: An async step awaits a Tokio timer
    Given a world that records async progress
    When an async step sleeps on a Tokio timer
    Then the timer elapsed

  Scenario: An async step receives from a channel fed by a spawned task
    Given a spawned task that sends 3 values through a channel
    When an async step receives every value from the channel
    Then the channel delivered 3 values in order

  Scenario: A later step awaits a task spawned by an earlier step
    Given a spawned task that yields before returning 42
    When an async step awaits the spawned task
    Then the awaited task returned 42

  Scenario: Synchronous and asynchronous steps share one scenario
    Given a world that records async progress
    When a synchronous step records progress
    And an async step yields 2 times
    And a synchronous step records progress
    Then the progress log interleaves the synchronous and resumed entries

  Scenario: A suspended step resumes on the harness runtime
    Given a world that records async progress
    When an async step notes its runtime before and after suspending
    Then both observations name the harness runtime
