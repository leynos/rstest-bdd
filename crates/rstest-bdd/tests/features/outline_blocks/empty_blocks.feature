Feature: Empty Examples blocks around populated siblings

  Scenario Outline: Empty siblings are ignored
    Given there are <count> units of "<item>"
    Then the delivery is accepted without extras

    Examples: header only before
      | count | item |
    Examples: tableless before
    Examples: populated
      | count | item |
      | 4     | figs |
    Examples: header only after
      | count | item |
    Examples: tableless after

  Scenario Outline: Only empty blocks are skipped
    Examples: tableless before
    Examples: header only
      | num |
    Examples: tableless after
