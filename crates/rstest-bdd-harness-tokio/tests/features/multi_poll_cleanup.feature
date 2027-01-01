Feature: Multi-poll async steps clean up their fixtures

  Scenario: A yielding async step drops its cleanup fixture once
    Given the multipoll counters are zero
    And a cleanup probe is held
    When an async step yields 3 times
    And an async step yields 3 times and returns an override
    Then the async step was resumed 6 times
