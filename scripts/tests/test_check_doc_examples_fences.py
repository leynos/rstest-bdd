"""Fenced-example detection tests for the documentation example checker.

These pin ``has_fenced_example``: which documentation lines form a complete,
non-empty code block. Parsing and surface tests live in the sibling modules.
"""

import typing as typ

import pytest
from doc_examples_fences import has_fenced_example

if typ.TYPE_CHECKING:
    import collections.abc as cabc


@pytest.mark.parametrize(
    ("docs", "expected"),
    [
        pytest.param((" ```", " code", " ```"), True, id="backtick-fence"),
        pytest.param((" ~~~rust", " code", " ~~~"), True, id="tilde-fence"),
        pytest.param((" ```rust", " code", " ```"), True, id="multi-line"),
        pytest.param((" No example here.",), False, id="prose-only"),
        pytest.param((), False, id="empty-doc"),
        pytest.param((" `inline` is not a block",), False, id="inline-code"),
        pytest.param(
            (" ```value``` is returned.",),
            False,
            id="inline-triple-backtick-span",
        ),
        pytest.param((" ```rust",), False, id="unterminated-fence"),
        pytest.param(
            (" ````rust", " ```", " ```"),
            False,
            id="shorter-fence-is-content",
        ),
        pytest.param((" ```rust", " ```"), False, id="empty-fence-block"),
        pytest.param(
            (" ~~~~text", " ~~~", " ~~~~"),
            True,
            id="shorter-fence-counts-as-body",
        ),
        pytest.param(
            ("  ```", "  ```", "  ```rust", " code", "  ```"),
            True,
            id="empty-block-then-complete",
        ),
        pytest.param(
            (" ~~~~", " ```rust", " code", " ```"),
            False,
            id="unclosed-fence-swallows-a-later-block",
        ),
    ],
)
def test_has_fenced_example(docs: cabc.Sequence[str], *, expected: bool) -> None:
    """Fenced blocks are detected and prose or inline code is rejected."""
    assert has_fenced_example(docs) is expected, (
        f"fenced-example detection disagreed for {docs!r}"
    )
