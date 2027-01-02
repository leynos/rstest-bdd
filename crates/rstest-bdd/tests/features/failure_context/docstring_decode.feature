Feature: Failure context for decoder failures
  Scenario: Decoder failure reports step and doc string lines
    Given the failure-context fixture is ready
    * the failure-context value is decoded
      """json
      not a number
      """
    Then a trailing failure-context step must not run
