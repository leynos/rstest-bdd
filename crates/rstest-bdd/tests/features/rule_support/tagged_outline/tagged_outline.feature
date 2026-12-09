Feature: Rule outline tag filtering
  Scenario: Untagged feature case
    When the untagged feature case runs
    Then the execution log is "unexpected: untagged feature case"

  @rule-tag
  Rule: Tagged rule
    Scenario Outline: Tagged outline
      When the rule outline case ran with <value>
      Then the execution log is "outline"

      @examples-tag
      Examples:
        | value |
        | one   |
        | two   |
      @other-tag
      Examples:
        | value |
        | three |