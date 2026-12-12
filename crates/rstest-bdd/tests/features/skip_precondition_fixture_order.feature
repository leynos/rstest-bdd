Feature: Precondition ordering against fixtures

  Scenario: a rejecting predicate is evaluated before a failing fixture
    Given a step that must never run

  Scenario: a passing predicate still propagates a failing fixture
    Given a step that must never run