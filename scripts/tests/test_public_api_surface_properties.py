"""Property tests for public-API surface comparison and diff parsing.

The surface helpers decide over input spaces rather than fixed examples:
recorded listings vary in line endings and blank edges, published diffs vary
in which sections carry items, and malformed output must fail closed. These
properties state those invariants and let Hypothesis search the space; the
named examples live in ``test_public_api_surface.py``.
"""

import pytest
from hypothesis import given
from hypothesis import strategies as st
from public_api_surface import (
    PublishedDiffError,
    compare_surfaces,
    listing_lines,
    parse_published_diff,
)

_ITEM = st.from_regex(r"pub (fn|struct|enum) [A-Za-z_][A-Za-z0-9_:]*", fullmatch=True)
_LINE_ENDING = st.sampled_from(["\n", "\r\n", "\r"])


def _section(heading: str, lines: list[str]) -> str:
    """Render one headed section, or its `(none)` marker when empty."""
    body = "\n".join(lines) if lines else "(none)"
    return f"{heading}\n{'=' * len(heading)}\n{body}"


def _document(
    removed: tuple[str, ...],
    changed: tuple[tuple[str, str], ...],
    added: tuple[str, ...],
) -> str:
    """Render sections the way `cargo public-api --color never diff` does."""
    return "\n\n".join((
        _section("Removed items from the public API", [f"-{item}" for item in removed]),
        _section(
            "Changed items in the public API",
            [line for old, new in changed for line in (f"-{old}", f"+{new}")],
        ),
        _section("Added items to the public API", [f"+{item}" for item in added]),
    ))


@st.composite
def _published_document(
    draw: st.DrawFn,
) -> tuple[
    str,
    tuple[str, ...],
    tuple[str, ...],
    tuple[tuple[str, str], ...],
]:
    """Draw a valid published diff and the item lists it renders."""
    removed = tuple(draw(st.lists(_ITEM, max_size=4)))
    added = tuple(draw(st.lists(_ITEM, max_size=4)))
    changed = tuple(draw(st.lists(st.tuples(_ITEM, _ITEM), max_size=3)))
    return _document(removed, changed, added), added, removed, changed


@given(_published_document())
def test_parse_published_diff_round_trips_generated_documents(
    case: tuple[
        str,
        tuple[str, ...],
        tuple[str, ...],
        tuple[tuple[str, str], ...],
    ],
) -> None:
    """Generated three-section documents parse back to their items."""
    text, added, removed, changed = case
    parsed = parse_published_diff(text)
    assert parsed.added == added, "the added items must survive a round trip"
    assert parsed.removed == removed, "the removed items must survive a round trip"
    assert parsed.changed == changed, "the changed pairs must survive a round trip"


@given(
    orphan=st.from_regex(r"[a-z][a-z0-9 .-]{0,20}", fullmatch=True),
    document=_published_document(),
)
def test_an_orphan_line_before_a_heading_is_rejected(
    orphan: str,
    document: tuple[
        str,
        tuple[str, ...],
        tuple[str, ...],
        tuple[tuple[str, str], ...],
    ],
) -> None:
    """Non-blank text outside every recognized section fails closed."""
    text = f"{orphan}\n{document[0]}"
    with pytest.raises(PublishedDiffError):
        parse_published_diff(text)


@given(item=_ITEM)
def test_an_unmarked_added_line_is_rejected(item: str) -> None:
    """An added section line without its `+` marker is a parse failure."""
    text = _section("Added items to the public API", [item])
    with pytest.raises(PublishedDiffError):
        parse_published_diff(text)


@given(item=_ITEM)
def test_an_unmarked_removed_line_is_rejected(item: str) -> None:
    """A removed section line without its `-` marker is a parse failure."""
    text = _section("Removed items from the public API", [item])
    with pytest.raises(PublishedDiffError):
        parse_published_diff(text)


@given(old=_ITEM)
def test_an_unpaired_changed_line_is_rejected(old: str) -> None:
    """A changed section with an odd number of lines fails closed."""
    text = _section("Changed items in the public API", [f"-{old}"])
    with pytest.raises(PublishedDiffError):
        parse_published_diff(text)


@given(old=_ITEM, new=_ITEM)
def test_a_reversed_changed_pair_is_rejected(old: str, new: str) -> None:
    """A changed pair must be a removed line followed by its added line."""
    text = _section("Changed items in the public API", [f"+{new}", f"-{old}"])
    with pytest.raises(PublishedDiffError):
        parse_published_diff(text)


@given(text=st.text(alphabet=" \t\r\n", max_size=10))
def test_whitespace_only_output_is_rejected(text: str) -> None:
    """Empty or whitespace-only output is not a clean, matching diff."""
    with pytest.raises(PublishedDiffError):
        parse_published_diff(text)


@given(text=st.from_regex(r"[a-z0-9 .-]{1,30}", fullmatch=True))
def test_output_without_a_heading_is_rejected(text: str) -> None:
    """Text that defines no recognized section is not an empty delta."""
    with pytest.raises(PublishedDiffError):
        parse_published_diff(text)


@st.composite
def _rendered_listing(
    draw: st.DrawFn,
) -> tuple[tuple[str, ...], str]:
    """Draw logical lines and one rendering with mixed line endings."""
    lines = tuple(draw(st.lists(_ITEM, max_size=6)))
    body = "".join(f"{line}{draw(_LINE_ENDING)}" for line in lines)
    leading = draw(st.sampled_from(["", "\n", "\r\n", "\r"]))
    trailing = draw(st.sampled_from(["", "\n", "\r\n", "\r\r\n", "\n\n"]))
    return lines, leading + body + trailing


@given(_rendered_listing())
def test_line_ending_variants_compare_equal(
    case: tuple[tuple[str, ...], str],
) -> None:
    """LF, CRLF, CR, and blank edges do not change a listing's comparison."""
    lines, text = case
    assert listing_lines(text) == lines, "line endings must normalize to the lines"
    canonical = "\n".join(lines)
    assert compare_surfaces(text, canonical).is_empty(), (
        "mixed endings must compare equal to the canonical listing"
    )
    assert compare_surfaces(canonical, text).is_empty(), (
        "the comparison must be symmetric across line-ending variants"
    )
