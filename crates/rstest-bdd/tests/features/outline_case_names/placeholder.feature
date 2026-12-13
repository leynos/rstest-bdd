Feature: Placeholder outline case names

  Scenario Outline: Running rows
    Given the label <label> is recorded

    Examples: Alpha
      | label |
      | basic |
      |       |
      | pro   |

    @slow
    Examples: Repeated
      | label |
      | same  |

    @fast
    Examples: Repeated
      | label |
      | same  |