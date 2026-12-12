"""Unit tests for the Rust source slice the example checker reads."""

import pytest
from rust_source_syntax import code_only, crate_root_reach, reaches_prelude

ROOT = "rstest_bdd"


@pytest.mark.parametrize(
    ("source", "hidden", "kept"),
    [
        ("// rstest_bdd::prelude::*;\nuse kept;", "prelude", "use kept;"),
        ("/* rstest_bdd::prelude */ use kept;", "prelude", "use kept;"),
        ("/* outer /* prelude */ still */ use kept;", "prelude", "use kept;"),
        ('let s = "rstest_bdd::prelude"; use kept;', "prelude", "use kept;"),
        ('let s = r#"rstest_bdd::prelude"#; use kept;', "prelude", "use kept;"),
        ('let s = br#"rstest_bdd::prelude"#; use kept;', "prelude", "use kept;"),
        ('let s = cr#"a " rstest_bdd::prelude "#; use kept;', "prelude", "use kept;"),
        ("let c = '\"'; use kept;", "prelude", "use kept;"),
    ],
    ids=[
        "line-comment",
        "block-comment",
        "nested-block-comment",
        "string",
        "raw-string",
        "raw-byte-string",
        "raw-c-string",
        "char-literal",
    ],
)
def test_code_only_hides_non_code(source: str, hidden: str, kept: str) -> None:
    """Comments and literals are blanked without touching surrounding code."""
    result = code_only(source)

    assert hidden not in result, "the non-code text should be blanked"
    assert kept in result, "the surrounding code should be preserved"


def test_code_only_preserves_lifetimes() -> None:
    """A lifetime is code, not a character literal."""
    source = "fn f<'a>(value: &'a str) -> &'a str { value }"

    assert code_only(source) == source, "lifetimes should survive sanitisation"


def test_code_only_preserves_comments_newlines() -> None:
    """Blanked comments keep one line per input line."""
    source = "a // comment\nb\n/* x\ny */ c"

    assert code_only(source).count("\n") == source.count("\n"), (
        "line structure should be preserved"
    )


@pytest.mark.parametrize(
    ("code", "expected"),
    [
        ("use rstest_bdd::prelude::*;", True),
        ("use rstest_bdd::{prelude::given};", True),
        ("use rstest_bdd::given;", False),
    ],
)
def test_reaches_prelude(code: str, *, expected: bool) -> None:
    """A direct or grouped prelude import reaches the prelude."""
    assert reaches_prelude(code, ROOT) is expected, (
        "the prelude check should classify the path"
    )


@pytest.mark.parametrize(
    ("code", "reported"),
    [
        ("use rstest_bdd::prelude::*;", False),
        ("use rstest_bdd:: prelude::*;", False),
        ("use rstest_bdd::{prelude::when};", False),
        ("use rstest_bdd::given;", True),
        ('#[rstest_bdd::given("a step")]', True),
        ("use rstest_bdd::{prelude::when, given};", True),
        ("use rstest_bdd::{prelude::*, given};", True),
    ],
)
def test_crate_root_reach(code: str, *, reported: bool) -> None:
    """Only paths that leave the prelude are reported."""
    outcome = crate_root_reach(code, ROOT)

    assert (outcome is not None) is reported, (
        "the crate-root check should classify the path"
    )
    if reported:
        assert ROOT in outcome, "the reported path should name the crate root"


def test_unbalanced_group_is_reported_without_raising() -> None:
    """A truncated use tree is reported rather than raising."""
    outcome = crate_root_reach("use rstest_bdd::{given;", ROOT)

    assert outcome is not None, "an unbalanced group still reaches the root"
