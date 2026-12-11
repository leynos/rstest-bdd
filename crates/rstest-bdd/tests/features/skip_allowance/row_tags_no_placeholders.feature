@feature_scope
Feature: Examples rows without step placeholders still carry tags
  @scenario_scope
  Scenario Outline: Skip rows without placeholders
    Given a scenario will be skipped

    @optional @allow_skipped
    Examples: Optional providers
      | provider |
      | preview  |

    @required
    Examples: Required providers
      | provider |
      | stable   |