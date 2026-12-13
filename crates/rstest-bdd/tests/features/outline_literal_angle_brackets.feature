Feature: Payloads

  Scenario Outline: Send an XML message
    When I send <label> items as <message><item><label></item></message>
    And the payload template is:
      """
      <message><item><label></item></message>
      """

    Examples:
      | label  |
      | apples |
      | pears  |