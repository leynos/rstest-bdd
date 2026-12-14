Feature: Named step arguments

  Scenario: Parameters bind by placeholder name
    Given 1 then 2

  Scenario: Explicit from names select placeholders
    Given from Alice to Bob

  Scenario: Type hints follow the placeholder they annotate
    Given the word "hello" and 7
