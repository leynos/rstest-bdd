Feature: Step return value lifetime under scenarios
  Scenario: A step-returned override outlives the generated body
    Given the order log is empty
    When a step returns an order probe
    Then the override is visible to a later step
