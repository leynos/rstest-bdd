Feature: Callable scenario examples

  Scenario: A row-free scenario that is not selected
    Given the counter starts at 5
    Then the counter reads 5

  Scenario: A callable scenario shares one harness context
    Given the counter starts at 7
    When the counter advances by 3
    Then the counter reads 10
