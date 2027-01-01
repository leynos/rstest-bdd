Feature: Panicking retained override
  Scenario: A panicking override destructor fails the generated test
    Given the panic cleanup log is empty
    When a step returns a panicking override
    Then the panic cleanup body runs

  Scenario: A failing scenario with a panicking override keeps the step failure
    Given the panic cleanup log is empty
    When a step returns a panicking override
    And the panic cleanup step fails
