Feature: Typed harness-context extractors
  Steps receive the harness context through Harness, HarnessMut, or the
  harness_context marker without naming the reserved fixture key.

  Scenario: Read and mutate the harness context through extractors
    Given the harness context starts at zero
    When a step increments the harness context through HarnessMut
    Then a step reading through Harness sees one increment
    And a step reading through the harness_context marker sees one increment

  Scenario: Mutate the harness context and world state in one step
    Given the extractor world starts empty
    When a step mutates the harness context and the world together
    Then the harness context and the world reflect the mutation

  Scenario: Read the harness context twice in one step
    Given the harness context starts at zero
    Then a step reading through two Harness parameters sees the same context

  Scenario: Request the harness context without a harness
    Given a step that reads the harness context through Harness
