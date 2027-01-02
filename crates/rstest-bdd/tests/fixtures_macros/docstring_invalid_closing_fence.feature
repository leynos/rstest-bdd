Feature: DocString closing fence

  Scenario: First closing fence has trailing text
    Given a step
      """json
      body""" trailing
      """
