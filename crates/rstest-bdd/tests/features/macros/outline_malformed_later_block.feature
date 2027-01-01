Feature: Malformed later block

  Scenario Outline: Later block has extra cell
    Given a precondition
    Examples: first
      | num |
      | 1   |
    Examples: second
      | num | text |
      | 2   | ok   |
      | 3   | bad  | extra |
