Feature: Macro differential policy outcomes

  Scenario: A failing step stops the scenario
    Given the differential log is empty
    And the differential log records before-failure
    When the differential step fails

  Scenario: An unattributed skip obeys the fail_on_skipped policy
    Given the differential log is empty
    And the differential log records before-skip
    And the differential skip step

  @allow_skipped
  Scenario: A permitted skip stops the scenario
    Given the differential log is empty
    And the differential log records before-skip
    And the differential allowed skip step
