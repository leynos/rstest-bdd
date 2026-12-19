Feature: Rule-owned outline failure-context codegen

  Rule: Failure-context rule
    Scenario Outline: Rule-owned outline compiles
      Given the value <value> is accepted

      Examples:
        | value |
        | first |
        |       |
        | second |
