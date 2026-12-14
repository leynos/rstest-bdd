"""Unit tests for resolving the paths a use declaration imports."""

import pytest
from hypothesis import assume, given
from hypothesis import strategies as st
from rust_use_trees import alias_bindings, imports_prelude_glob, reaches_prelude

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


@pytest.mark.parametrize(
    ("code", "expected"),
    [
        ("use rstest_bdd::prelude::*;", True),
        ("use {rstest_bdd::prelude::*};", True),
        ("use rstest_bdd::prelude::Slot;", False),
        ("use rstest_bdd::prelude::given;", False),
    ],
)
def test_imports_prelude_glob(code: str, *, expected: bool) -> None:
    """Only a glob import binds every name the prelude exports."""
    assert imports_prelude_glob(code, ROOT) is expected, (
        "the glob check should classify the import"
    )


IDENTIFIER = st.from_regex(r"[a-z][a-z0-9_]{0,8}", fullmatch=True)


@given(root=IDENTIFIER, alias=IDENTIFIER)
def test_reaches_prelude_through_a_renamed_root(root: str, alias: str) -> None:
    """Renaming the root preserves prelude reach through the alias."""
    assume(root != "prelude")
    assume(alias != "prelude")
    assume(alias != root)

    direct = f"use {root}::prelude::*;"
    renamed = f"use {root} as {alias};\nuse {alias}::prelude::*;"

    assert reaches_prelude(direct, root), "the direct import should reach"
    assert reaches_prelude(renamed, alias), (
        "the alias should reach the prelude when it is the given root"
    )


@given(root=IDENTIFIER, space=st.sampled_from(["", " ", "\n"]))
def test_reaches_prelude_is_stable_under_grouping(root: str, space: str) -> None:
    """Grouping or spacing a use tree does not change prelude reach."""
    assume(root != "prelude")

    plain = f"use {root}::prelude::*;"
    grouped = f"use {{{root}::prelude::*}};"
    spaced = f"use {root}{space}::{space}prelude::*;"

    assert reaches_prelude(plain, root), "the plain import should reach"
    assert reaches_prelude(grouped, root), "grouping should not lose the import"
    assert reaches_prelude(spaced, root), "spacing should not lose the import"


def test_alias_bindings_resolve_grouped_prefixes() -> None:
    """Each grouped member keeps its own resolved path."""
    bindings = alias_bindings(
        "use {support::{Thing, rstest_bdd as helper}, rstest_bdd as bdd};"
    )

    by_alias = {alias: path for path, alias in bindings}
    assert by_alias["helper"] == ("support", "rstest_bdd"), (
        "the nested member should inherit the support prefix"
    )
    assert by_alias["bdd"] == ("rstest_bdd",), (
        "the root member must not inherit the nested prefix"
    )


def test_alias_bindings_accept_whitespace_after_as() -> None:
    """`as` may be followed by a tab or a newline, not only a space."""
    bindings = alias_bindings("use rstest_bdd as\tbdd;\nuse rstest_bdd as\nbdd2;")

    assert bindings == [
        (("rstest_bdd",), "bdd"),
        (("rstest_bdd",), "bdd2"),
    ], "tab and newline separators should bind the renamed alias"


def test_alias_bindings_keep_a_trailing_combining_mark() -> None:
    """A complete facade binding survives a trailing combining mark."""
    bindings = alias_bindings(
        "use rstest_bdd as bdd\u0301;\nuse bdd\u0301::given as setup;"
    )

    assert bindings == [
        (("rstest_bdd",), "bdd\u0301"),
        (("bdd\u0301", "given"), "setup"),
    ], "the complete binding should be followed by an import through it"
