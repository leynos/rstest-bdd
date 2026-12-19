Feature: Regular failure-context codegen

  Scenario: Regular scenario compiles
    Given a failure-context precondition
    When the failure-context action runs
    Then a failure-context result is produced
