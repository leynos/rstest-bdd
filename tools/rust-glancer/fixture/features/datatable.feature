Feature: Data tables

  Scenario: Rows are parsed
    Given a table
      | count | label |
      | 2     | two   |
    Then the total is 2
