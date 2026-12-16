@feature_scope
Feature: Outline row tags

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
    Given a scenario completes successfully

    @available
    Examples: Available providers
      | provider |
      | healthy  |
