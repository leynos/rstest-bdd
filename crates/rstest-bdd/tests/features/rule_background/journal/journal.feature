Feature: Ledgers
  Background:
    Given the journal contains "feature"

  Scenario: Feature-level control
    Then the journal contains exactly "feature"

  Rule: Late payments
    Background:
      Given I append "late-rule" to the journal

    Scenario: Rule-owned case
      Then the journal contains exactly "feature,late-rule"

    Scenario Outline: Rule-owned outline
      When I append "<row>" to the journal
      Then the journal contains exactly "feature,late-rule,<row>"

      Examples:
        | row    |
        | first  |
        | second |

  Rule: Early payments
    Background:
      Given I append "early-rule" to the journal

    Scenario: Sibling control
      Then the journal contains exactly "feature,early-rule"