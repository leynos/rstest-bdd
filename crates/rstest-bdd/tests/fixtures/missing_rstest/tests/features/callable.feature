Feature: Callable scenario without rstest

  Scenario: A callable scenario runs without rstest
    Given a callable precondition
    When a callable action occurs
    Then the callable outcome is observed
