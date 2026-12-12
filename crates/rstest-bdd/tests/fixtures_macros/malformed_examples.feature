Feature: Malformed examples

  Scenario Outline: Annotated docstring
    Given a step <value>
      """json
      {"id": <value>}
    Examples:
      | value | other |
      | 1 |
