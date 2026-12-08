Feature: Empty backgrounds
  Background:

  Scenario: Empty feature background control
    Then the journal is empty

  Rule: Empty rule background
    Background:

    Scenario: Empty rule background case
      When I append "scenario" to the journal
      Then the journal contains exactly "scenario"