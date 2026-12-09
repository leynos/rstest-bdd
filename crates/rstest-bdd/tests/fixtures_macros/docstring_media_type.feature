Feature: Docstring media types

  Scenario: Annotated docstrings compile
    Given a docstring is journalled
      """
      bare
      """
    And a docstring is journalled
      """json
      {"id": 7}
      """
    And a docstring is journalled
      """application/json; charset=utf-8
      {"id": 7}
      """