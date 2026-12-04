Feature: Third-party harness with an async runtime

  Scenario: A third-party harness awaits a suspending step
    Given a third-party harness with its own runtime
    When an async step suspends twice under the third-party harness
    Then the third-party harness resumed the step twice

  Scenario: A harness abandons a suspended scenario
    When an async step suspends twice under the third-party harness
    Then the third-party harness resumed the step twice
