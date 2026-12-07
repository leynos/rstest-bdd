Feature: Wildcard steps
  Scenario: Bullet after When
    Given an open ledger
    When the invoice is paid
    * the ledger balances after the action

  Scenario: Bullet after Then
    Given an open ledger
    When the invoice is paid
    Then a late fee is charged
    * a fee note is posted

  Scenario: Bullet before any primary keyword
    * an open ledger
    Then a late fee is charged