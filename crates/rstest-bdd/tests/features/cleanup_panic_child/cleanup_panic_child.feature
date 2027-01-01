Feature: Panicking retained override through scenarios
  Scenario: The scenarios frontend propagates a panicking override destructor
    Given the child cleanup log is empty
    When a step returns a child cleanup probe
    Then the child cleanup body runs
