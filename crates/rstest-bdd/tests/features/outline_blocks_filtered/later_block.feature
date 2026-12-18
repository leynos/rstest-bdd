Feature: Filtering block-local outline rows

  Scenario Outline: Filtered stock delivery
    Given there are <count> units of "<item>"
    When the supplier adds a note:
      """
      Order for <count> x <item>
      """
    And the stock table records:
      | item   | count |
      | <item> | <count> |
    Then the filtered delivery is accepted

    @drop
    Examples: Earlier dropped
      | item  | count |
      | mango | 9     |

    @keep
    Examples: Later kept
      | count | item  | note       |
      | 3     | pears | bulk order |
