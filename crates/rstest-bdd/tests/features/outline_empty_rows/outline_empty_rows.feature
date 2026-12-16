Feature: Empty Examples rows are skipped consistently

  Scenario Outline: Surviving rows keep their own substituted steps
    When the outline value is <value>

    Examples:
      | value |
      |       |
      | alpha |
      |       |
      | beta  |
