"""Unit tests for resolving the paths a use declaration imports."""

import pytest
from rust_use_trees import reaches_prelude

ROOT = "rstest_bdd"


@pytest.mark.parametrize(
    ("code", "expected"),
    [
        ("use rstest_bdd::prelude::*;", True),
        ("use{rstest_bdd::prelude::*};", True),
        ("use support::r#use::rstest_bdd::prelude::*;", False),
        ("use rstest_bdd::{prelude::given};", True),
        ("use {support::{Thing, rstest_bdd::prelude::*}};", False),
        ("use {Thing, rstest_bdd::prelude::*};", True),
        ("use {std::{fmt, io}, rstest_bdd::prelude::*};", True),
        ("use support::{rstest_bdd::prelude::*};", False),
        ("use rstest_bdd::given;", False),
        ("use {support::rstest_bdd::prelude::*};", False),
        ("use {my_rstest_bdd::prelude::*};", False),
        ("use {rstest_bdd::prelude::*};", True),
        ("use {rstest_bdd as bdd, rstest_bdd::prelude::*};", True),
    ],
)
def test_reaches_prelude(code: str, *, expected: bool) -> None:
    """A use tree reaches the prelude only when its resolved path does."""
    assert reaches_prelude(code, ROOT) is expected, (
        "the prelude check should classify the path"
    )


def test_reaches_prelude_through_a_unicode_alias() -> None:
    """A Unicode alias is matched in full as a use-tree prefix."""
    code = "use rstest_bdd as bddé;\nuse bddé::prelude::*;"

    assert reaches_prelude(code, "bddé"), "the alias should resolve to the prelude"
