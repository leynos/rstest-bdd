Feature: Wildcard steps
  Background:
    Given an open ledger
    When the invoice is paid

  Scenario: Bullet inherits the background keyword
    * the ledger balances after the action

  Scenario: Consecutive bullets
    * the ledger balances after the action
    * a second balance check is posted

  Scenario: Conjunction after a bullet
    * the ledger balances after the action
    And a conjunction note is posted

  Scenario: Bullet after Then
    Then a late fee is charged
    * a fee note is posted

  Scenario Outline: Bullet in an outline row
    * a row note is posted for <value>
    Then a late fee is charged

    Examples:
      | value |
      | one   |
      | two   |