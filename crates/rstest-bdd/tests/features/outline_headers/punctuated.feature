Feature: Outline header punctuation

  Scenario Outline: Spaced and punctuated headers
    When the header values are <start count> and <item-id>

    Examples:
      | start count | item-id |
      | 3           | apples  |