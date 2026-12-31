Feature: Attributed docstring bindings compile

  Scenario: Owned and decoded bindings expand
    Given a docstring is owned
      """text/plain
      owned
      """
    And a docstring is decoded
      """
      key=value
      """
