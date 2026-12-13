Feature: Literal angle-bracket text in scenario outlines

  Scenario Outline: Only declared Examples columns are substituted
    When the step text is "<note><label> and <label></note>"
    And the docstring is:
      """
      <message><item id="<id>"><label></item><label></message>
      """
    And the table is:
      | tag     | value           |
      | <item>  | <label>/<label> |
      | Vec<T>  | <second>        |
    Then the content was built from "<label>", "<id>" and "<second>"

    Examples:
      | label  | id | second  |
      | apples | 7  | <label> |
      | pears  | 9  | <id>    |
