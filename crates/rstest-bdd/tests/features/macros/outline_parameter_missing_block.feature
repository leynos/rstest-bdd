Feature: Outline errors

  Scenario Outline: Parameter missing from one block
    Given a precondition
    When an action occurs
    Then a result is produced

    Examples: first
        | count | item  |
        | 1     | apple |

    Examples: second
        | count |
        | 2     |
