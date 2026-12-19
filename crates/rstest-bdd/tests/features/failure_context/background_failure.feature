Feature: Failure context for feature background
  Background:
    Given the failure-context fixture is ready
    And the failure-context background fails

  Scenario: Feature background failure reports its source
    Then a trailing failure-context step must not run
