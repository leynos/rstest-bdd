Feature: Outline case names stay lint-clean

  Scenario Outline: Names
    Given the label <label> is accepted

    Examples:
      | label |
      | 5     |
      | type  |
      | gen   |
      | !!!   |
      | a--b  |
      | same  |
      | same  |