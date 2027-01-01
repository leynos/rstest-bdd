Feature: Macro differential vocabulary

  Scenario: Regular passing scenario with a value return
    Given the differential log is empty
    And the differential log records given
    When the differential value 7 is returned
    Then the differential log is [given, returned:7]

  Rule: Differential rules
    Background:
      Given the differential log is empty
      And the differential log records ruled

    Scenario: Rule background precedes its scenario steps
      Then the differential log is [ruled]

    Scenario Outline: Outline rows substitute <row>
      Given the differential log is empty
      And the differential log records ruled
      When the differential row <row> is recorded
      Then the differential log is [ruled, row:<row>]

      @fast
      Examples: fast rows
        | row |
        | 1   |
        | 2   |

      @slow
      Examples: slow rows
        | row |
        | 3   |
