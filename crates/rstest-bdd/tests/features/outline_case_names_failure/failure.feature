Feature: Outline failure row

  Scenario Outline: A row checks
    Given the label <label> is checked

    Examples:
      | label  |
      | fine   |
      | broken |