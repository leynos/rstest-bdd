Feature: Shared resolution corpus
  Scenario: exact literal wins over a generic pattern
    Given corpus exact phrase

  Scenario: typed placeholder breaks an equal literal score
    Given corpus typed value 7

  Scenario: more literal characters win
    Given corpus overlap apples today

  Scenario: same specificity in distinct libraries ties
    Given corpus tie phrase

  Scenario: raw exact text whose regex rejects itself
    Given corpus raw {n:u32}

  Scenario: no definition matches
    Given corpus missing phrase

  Scenario: keyword mismatch is absent
    When corpus exact phrase

  Scenario: global vocabulary resolves only when selected
    Given corpus global apple

  Scenario: attachment mismatch identifies the exact winner
    Given corpus attachment phrase
      """
      payload
      """
