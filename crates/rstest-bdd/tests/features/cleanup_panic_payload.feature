Feature: Panicking panic-payload destructor
  Scenario: two hostile payloads are disposed without aborting the generated test
    Given the hostile payload log is empty
    When a step returns a hostile payload
    And a step returns a second hostile payload
    Then the hostile payload body runs

  Scenario: a failing scenario with a hostile payload keeps the step failure
    Given the hostile payload log is empty
    When a step returns a hostile payload
    And the hostile payload step fails
