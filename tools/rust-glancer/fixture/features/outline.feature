Feature: Outline

  Scenario Outline: Adds
    Given a number <n>
    When it is doubled
    Then the result is <result>

    Examples:
      | n | result |
      | 1 | 2      |
      | 2 | 4      |
