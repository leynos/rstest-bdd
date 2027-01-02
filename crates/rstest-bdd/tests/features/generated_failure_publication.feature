Feature: Generated scenario failure publication

  Scenario: A generated step panic publishes one failed record
    Given a generated passing step runs
    When a generated panicking step runs
    Then a generated trailing step must not run

  Scenario: A generated fallible step error publishes one failed record
    Given a generated passing step runs
    When a generated fallible step returns an error
    Then a generated trailing step must not run

  Scenario: A generated skip bypasses a later failing step
    Given a generated passing step runs
    When a generated skipping step runs
    Then a generated trailing failing step must not run
