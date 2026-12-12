Feature: Frontend-supplied source identity survives every terminal outcome

  Scenario: A failing step keeps its line and column after folding
    Given a plan named "toml failure" sourced from "spec/cases.toml"
    And the plan has a passing step at line 8 column 3
    And the plan has a failing step at line 9 column 5
    And the plan has a passing step at line 10 column 3
    When the plan is executed synchronously
    And the outcome is folded for the harness
    Then the failure reports "spec/cases.toml" at line 9 column 5
    And step 2 is recorded as bypassed at line 10 column 3

  Scenario: A forced skip keeps its location after folding
    Given a plan named "forced skip" sourced from "notes/demo.md"
    And the plan has a skipping step at line 21 column 1
    And skipped steps fail the suite
    When the plan is executed asynchronously
    And the outcome is folded for the harness
    Then the failure reports "notes/demo.md" at line 21 column 1

  Scenario: An undefined step reports where it was written
    Given a plan named "undefined" sourced from "urn:example:doc-7"
    And the plan has a missing step at line 4 column 2
    When the plan is executed through both runners
    Then both outcomes report "urn:example:doc-7" at line 4 column 2

  Scenario: An empty plan names its own document
    Given a plan named "empty" sourced from "notes/empty.md" at line 30
    When the plan is executed synchronously
    And the outcome is folded for the harness
    Then the failure names "notes/empty.md" at scenario line 30
    And the failure reports no step location

  Scenario: A step without a location still names its document
    Given a plan named "unlocated" sourced from "notes/unlocated.md"
    And the plan has a failing step without a location
    When the plan is executed synchronously
    And the outcome is folded for the harness
    Then the failure names "notes/unlocated.md" with no scenario line
    And the failure reports no step location