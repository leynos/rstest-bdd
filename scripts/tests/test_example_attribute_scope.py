"""Scope tests for the example source policy."""

import typing as typ

from check_example_imports import check_example_imports
from example_import_cases import (
    CFG_ATTR_CANONICAL_SOURCE,
    CFG_ATTR_MULTI_SOURCE,
    FACADE_MANIFEST,
    FIXTURE_ONLY_SOURCE,
    LOCAL_GIVEN_MACRO_SOURCE,
    LOCAL_SCENARIO_MACRO_SOURCE,
    NESTED_CFG_ATTR_PREDICATE_SOURCE,
    PRELUDE_SOURCE,
    QUALIFIED_SCENARIO_MACRO_SOURCE,
    SELECTIVE_PRELUDE_SCENARIO_SOURCE,
    write_example,
)

if typ.TYPE_CHECKING:
    from pathlib import Path


def test_reports_a_canonical_step_name_in_a_conditional_attribute(
    tmp_path: Path,
) -> None:
    """A canonical step name applied by cfg_attr still selects the source."""
    write_example(
        tmp_path,
        "cfg-attr-canonical",
        FACADE_MANIFEST,
        {"tests/steps.rs": CFG_ATTR_CANONICAL_SOURCE},
    )

    violations = check_example_imports(tmp_path)

    assert any("without importing" in violation for violation in violations), (
        "a step applied by cfg_attr should require the prelude import"
    )


def test_reports_a_nested_cfg_attr_predicate_as_no_scan(
    tmp_path: Path,
) -> None:
    """A nested cfg_attr predicate supplies no step attribute."""
    write_example(
        tmp_path,
        "nested-cfg-attr-predicate",
        FACADE_MANIFEST,
        {"tests/steps.rs": NESTED_CFG_ATTR_PREDICATE_SOURCE},
    )

    violations = check_example_imports(tmp_path)

    assert any(
        "the source rule checked nothing" in violation for violation in violations
    ), "`given` as a nested predicate is not an applied step attribute"


def test_reports_steps_after_another_conditional_attribute(
    tmp_path: Path,
) -> None:
    """Every attribute after a cfg_attr predicate is applied."""
    write_example(
        tmp_path,
        "cfg-attr-multi",
        FACADE_MANIFEST,
        {"tests/steps.rs": CFG_ATTR_MULTI_SOURCE},
    )

    violations = check_example_imports(tmp_path)

    assert any("without importing" in violation for violation in violations), (
        "a step after another applied attribute should require the prelude import"
    )


def test_ignores_a_fixture_attribute_with_a_step_named_path(
    tmp_path: Path,
) -> None:
    """An intermediate step-named path segment is not a step attribute."""
    write_example(
        tmp_path,
        "fixture-only",
        FACADE_MANIFEST,
        {"tests/fixture.rs": FIXTURE_ONLY_SOURCE, "tests/steps.rs": PRELUDE_SOURCE},
    )

    assert not check_example_imports(tmp_path), (
        "`#[support::scenario::fixture]` applies no step attribute"
    )


def test_ignores_an_unrelated_scenario_macro(tmp_path: Path) -> None:
    """A local `scenarios!` macro is not the facade macro."""
    write_example(
        tmp_path,
        "local-scenario-macro",
        FACADE_MANIFEST,
        {
            "tests/local.rs": LOCAL_SCENARIO_MACRO_SOURCE,
            "tests/steps.rs": PRELUDE_SOURCE,
        },
    )

    assert not check_example_imports(tmp_path), (
        "a local `scenarios!` macro should not select the source"
    )


def test_reports_a_qualified_scenario_macro(tmp_path: Path) -> None:
    """A qualified bulk-macro invocation is subject to the source rule."""
    write_example(
        tmp_path,
        "qualified-scenario-macro",
        FACADE_MANIFEST,
        {
            "tests/steps.rs": QUALIFIED_SCENARIO_MACRO_SOURCE,
            "tests/other.rs": PRELUDE_SOURCE,
        },
    )

    violations = check_example_imports(tmp_path)

    assert any("crate root" in violation for violation in violations), (
        "`rstest_bdd::scenarios!` should select the source"
    )


def test_ignores_a_local_scenario_macro_after_a_selective_import(
    tmp_path: Path,
) -> None:
    """A selective prelude import does not bind every step name."""
    write_example(
        tmp_path,
        "selective-prelude-scenario",
        FACADE_MANIFEST,
        {
            "tests/local.rs": SELECTIVE_PRELUDE_SCENARIO_SOURCE,
            "tests/steps.rs": PRELUDE_SOURCE,
        },
    )

    assert not check_example_imports(tmp_path), (
        "only a prelude glob should seed the canonical step names"
    )


def test_ignores_a_local_given_macro(tmp_path: Path) -> None:
    """A local `given!` macro is not the facade bulk macro."""
    write_example(
        tmp_path,
        "local-given-macro",
        FACADE_MANIFEST,
        {
            "tests/local.rs": LOCAL_GIVEN_MACRO_SOURCE,
            "tests/steps.rs": PRELUDE_SOURCE,
        },
    )

    assert not check_example_imports(tmp_path), (
        "only aliases of `scenarios` should select a macro invocation"
    )
