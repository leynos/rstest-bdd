Feature: Outline failure-context codegen without cases

  Scenario Outline: Header-only outline compiles
    Given a failure-context precondition

    Examples:
      | value |
