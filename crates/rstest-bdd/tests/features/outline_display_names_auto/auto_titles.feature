Feature: Autodiscovered outline display names

  Scenario Outline: Auto accepts the <plan> plan
    Given the auto row is <plan>

    Examples:
      | plan  |
      | basic |
      | pro   |
