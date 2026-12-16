Feature: Scenario Outline display names

  Scenario Outline: Title-only accepts the <plan> plan
    Given a supported plan

    Examples:
      | plan  |
      | basic |
      | pro   |

  Scenario Outline: Correlated accepts the <plan> plan
    Given the correlated row is <plan>

    Examples:
      | plan  |
      | basic |
      | pro   |

  Scenario Outline: Selected accepts the <plan> plan
    Given the selected row is <plan>

    Examples:
      | plan  |
      | basic |
      | pro   |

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

  Scenario Outline: Failure accepts the <plan> plan
    Given a failing plan

    Examples:
      | plan |
      | pro  |

  Scenario Outline: Partial <plan> plan (<note>)
    Given the partly blank row is <plan>

    Examples:
      | plan  | note |
      | basic |      |
