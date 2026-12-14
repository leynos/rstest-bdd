"""Scope tests for prelude-module aliases and current-crate declarations.

A glob can reach the prelude through a module alias, and every grouped
prelude alias binds independently. These cases check that the source policy
still selects such a file, and that a current-crate alias is not a facade
binding.
"""

import typing as typ

import pytest
from check_example_imports import check_example_imports
from example_alias_scope_cases import (
    CHAINED_PRELUDE_ALIAS_SOURCE,
    CURRENT_CRATE_ALIAS_SOURCE,
    GROUPED_PRELUDE_ALIAS_SOURCE,
    PRELUDE_MODULE_ALIAS_GLOB_SOURCE,
)
from example_import_cases import FACADE_MANIFEST, PRELUDE_SOURCE, write_example

if typ.TYPE_CHECKING:
    from pathlib import Path


class SelectedAliasCase(typ.NamedTuple):
    """One alias spelling the scope filter must select, and its report."""

    example: str
    source: str
    expected: str
    reason: str


SELECTED_ALIAS_CASES = [
    SelectedAliasCase(
        "prelude-module-alias-glob",
        PRELUDE_MODULE_ALIAS_GLOB_SOURCE,
        "crate root",
        "a glob through a prelude-module alias must seed the canonical names",
    ),
    SelectedAliasCase(
        "chained-prelude-alias",
        CHAINED_PRELUDE_ALIAS_SOURCE,
        "crate root",
        "a glob through a rebound prelude alias must seed the canonical names",
    ),
    SelectedAliasCase(
        "grouped-prelude-alias",
        GROUPED_PRELUDE_ALIAS_SOURCE,
        "crate root",
        "every grouped prelude alias must be resolved independently",
    ),
]


@pytest.mark.parametrize("case", SELECTED_ALIAS_CASES, ids=lambda case: case.example)
def test_reports_a_prelude_alias_source(
    tmp_path: Path, case: SelectedAliasCase
) -> None:
    """A prelude-alias spelling still selects the source for the policy."""
    write_example(
        tmp_path,
        case.example,
        FACADE_MANIFEST,
        {"tests/steps.rs": case.source, "tests/other.rs": PRELUDE_SOURCE},
    )

    violations = check_example_imports(tmp_path)

    assert any(case.expected in violation for violation in violations), case.reason


def test_accepts_a_current_crate_alias(tmp_path: Path) -> None:
    """`extern crate self as local;` is not a facade binding."""
    write_example(
        tmp_path,
        "current-crate-alias",
        FACADE_MANIFEST,
        {"tests/steps.rs": CURRENT_CRATE_ALIAS_SOURCE},
    )

    assert not check_example_imports(tmp_path), (
        "a current-crate alias should not break alias expansion"
    )
