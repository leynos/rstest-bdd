Feature: Filtered autodiscovered outline display names

  Scenario Outline: Filtered accepts the <plan> plan
    Given the filtered plan is <plan>

    @slow
    Examples:
      | plan  |
      | basic |

    @fast
    Examples:
      | plan |
      | pro  |
