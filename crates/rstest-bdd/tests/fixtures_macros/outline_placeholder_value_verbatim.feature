Feature: Placeholder-like Examples values compile

  Scenario Outline: Substituted values are kept verbatim
    When the value is <first>

    Examples:
      | first    | second |
      | <second> | x      |