Feature: Literal angle-bracket text compiles

  Scenario Outline: Undeclared tokens are literal text
    Given the payload <message><label></message> for <undeclared>

    Examples:
      | label  |
      | apples |
