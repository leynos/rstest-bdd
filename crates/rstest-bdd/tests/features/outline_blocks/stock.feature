Feature: Block-local outline headers

  Scenario Outline: Receive stock
    Given there are <count> units of "<item>"
    When the supplier adds a note:
      """
      Order for <count> x <item>
      """
    And the stock table records:
      | item   | count |
      | <item> | <count> |
    Then the delivery is accepted

    Examples: Standard ordering
      | item   | count |
      | apples | 2     |

    Examples: Supplier ordering
      | count | item  | note       |
      | 3     | pears | bulk order |
