Feature: Empty Examples blocks around populated siblings

  Scenario Outline: Empty siblings are ignored
    Given there are <count> units of "<item>"
    Then the delivery is accepted without extras

    Examples: header only
      | count | item |
    Examples: populated
      | count | item |
      | 4     | figs |
    Examples:
