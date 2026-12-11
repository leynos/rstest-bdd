@feature_scope
Feature: Examples rows carry their own tags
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