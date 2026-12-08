@feature_scope
Feature: Scenarios macro row tags
  @scenario_scope
  Scenario Outline: Check <provider>
    Given the <provider> integration is unavailable

    @optional @allow_skipped
    Examples: Optional providers
      | provider |
      | preview  |

    @required
    Examples: Required providers
      | provider |
      | stable   |

  @scenario_scope
  Scenario Outline: Rows without placeholders
    Given a scenario will be skipped

    @optional @allow_skipped
    Examples: Optional providers
      | provider |
      | preview  |

    @required
    Examples: Required providers
      | provider |
      | stable   |