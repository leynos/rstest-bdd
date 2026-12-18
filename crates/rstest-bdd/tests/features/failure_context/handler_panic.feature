Feature: Failure context for handler panic
  Scenario: Handler panic reports its source
    Given the failure-context fixture is ready
    * the failure-context step fails
    Then a trailing failure-context step must not run
