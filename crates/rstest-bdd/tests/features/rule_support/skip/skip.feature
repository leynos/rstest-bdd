Feature: Rule skip allowance
  Scenario: Feature-level skip control
    Given a feature-level skipped step

  @allow_skipped
  Rule: skipping rule
    Scenario: Rule allows skipping
      Given a skipped rule step