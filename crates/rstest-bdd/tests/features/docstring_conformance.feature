Feature: Attributed docstring conformance

  Background:
    Given the conformance background docstring is recorded
      """text/x-background
      background-body
      """

  @conformance
  Scenario Outline: outline varies content and annotation
    Given the conformance outline docstring is recorded
      """<fmt>
      body:<value>
      """
    Examples: first block
      | fmt  | value |
      | json | one   |
      | yaml | two   |

    @secondary
    Examples: second block
      | fmt | value |
      | xml | three |

  @conformance
  Scenario Outline: outline annotation-only placeholder

    Given the conformance outline docstring is recorded
      """<fmt>
      plain body
      """

    Examples:
      | fmt  |
      | text |
      | json |

  @conformance
  Scenario Outline: outline substituted values are never rescanned
    Given the conformance outline docstring is recorded
      """fmt-<first>
      body:<first>
      """

    Examples:
      | first    | second |
      | <second> | 42     |

  @conformance
  Scenario: literal angle brackets and single-pass values stay verbatim
    Given the conformance outline docstring is recorded
      """application/json
      <message><item>literal</item></message>
      """
    And the conformance decoding step records its payload
      """json
      {"id": 1}
      """

  @conformance @allow_skipped
  Scenario: bypassed step never decodes
    Given the conformance bypass step asks to skip
    And the conformance counted decode step is run
      """json
      {"id": 2}
      """

  @conformance
  Scenario: async step receives attributed docstring
    Given the conformance async decode step records its payload
      """text/plain
      async-body
      """
    Then the conformance async record equals "async-body" with annotation "text/plain"

  @conformance
  Rule: conformance rule
    Background:
      Given the conformance rule background docstring is recorded
        """text/x-rule-background
        rule-background-body
        """

    Scenario: rule background and scenario docstring
      Given the conformance rule step records its docstring
        """text/x-rule-scenario
        rule-scenario-body
        """
