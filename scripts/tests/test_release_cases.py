"""Regression tests for the qualification matrix's canaries and cases.

Each consumer declares every direct dependency with an unused-dependency lint
denied, so a canary must use each declared root and a case must declare every
crate its canary or generated scenario code names. These tests pin the matrix
combinations that previously failed to compile.
"""

from release_canaries import (
    NODEFAULT_CANARY,
    PRELUDE_SCENARIO,
    TOKIO_FEATURE,
    TOKIO_SCENARIO,
)
from release_cases import case_by_name


def test_nodefault_case_runs_the_prelude_scenario() -> None:
    """The nodefault case runs a scenario that uses its declared ``rstest`` root."""
    case = case_by_name("library-scenario-nodefault")

    assert case.roots == (
        ("rstest-bdd", "=0.7.0", (), False),
        ("rstest", "0.26.1", (), True),
    ), case.roots
    assert case.canary == NODEFAULT_CANARY, case.canary
    assert case.canary.count("#[given(") == PRELUDE_SCENARIO.count("#[given("), (
        case.canary
    )


def test_gpui_case_declares_the_canary_and_macro_dependencies() -> None:
    """The GPUI canary declares every crate its source and generated code name."""
    case = case_by_name("gpui-adapter")
    roots = {name: requirement for name, requirement, _, _ in case.roots}

    assert roots["rstest"] == "0.26.1", roots
    assert roots["rstest-bdd"] == "=0.7.0", roots
    assert roots["rstest-bdd-harness-gpui"] == "=0.7.0", roots
    assert roots["rstest-bdd-macros"] == "=0.7.0", roots
    assert roots["gpui"] == "=0.3.0", roots
    assert case.floor == "1.100", case.floor
    assert "use rstest::fixture;" in case.canary, case.canary


def test_tokio_feature_exercises_the_harness_context_step() -> None:
    """The Tokio scenario runs the ``#[harness_context]`` step it defines."""
    assert "When I reach the harness context through the marker" in TOKIO_FEATURE, (
        TOKIO_FEATURE
    )
    assert (
        '#[when("I reach the harness context through the marker")]' in TOKIO_SCENARIO
    ), TOKIO_SCENARIO
    assert "#[harness_context]" in TOKIO_SCENARIO, TOKIO_SCENARIO
