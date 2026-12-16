"""Property and example tests for the delimiter and balanced-group helpers.

The checker splits use trees and applied attributes at top-level commas and
extracts balanced groups. The properties build balanced text by construction,
so the generator never asks the function under test whether its input is
balanced, and each weak invariant is paired with an explicit example.
"""

from hypothesis import given
from hypothesis import strategies as st
from rust_attribute_syntax import _matching_paren, _top_level_split
from rust_source_syntax import _group_end, group_body, group_members

# Leaf text with no brackets, so it cannot fake balance.
PLAIN_LEAF = st.text(alphabet="abc ", max_size=6)
PLAIN_TEXT = st.text(alphabet=st.sampled_from("ab{}()[], "), max_size=40)


@st.composite
def balanced_text(draw: st.DrawFn, depth: int = 0) -> str:
    """Build balanced text by construction, without calling the parser."""
    parts: list[str] = []
    for _ in range(draw(st.integers(min_value=0, max_value=3))):
        if depth >= 3 or draw(st.booleans()):
            parts.append(draw(PLAIN_LEAF))
            continue
        open_bracket, close_bracket = draw(
            st.sampled_from([("{", "}"), ("(", ")"), ("[", "]")])
        )
        parts.append(open_bracket + draw(balanced_text(depth + 1)) + close_bracket)
    return "".join(parts)


def test_group_body_keeps_a_nested_body() -> None:
    """Nested groups stay inside the outer body."""
    assert group_body("{a{b}c}d") == "a{b}c", (
        "a depth-unaware implementation would stop at the first brace"
    )


def test_group_body_returns_none_for_unbalanced_input() -> None:
    """Unbalanced or absent closing braces yield ``None``."""
    assert group_body("{a") is None, "a missing closing brace is unbalanced"
    assert group_body("{a}}") == "a", "the first balanced group ends the body"
    assert group_body("plain") is None, "text that does not open a group has no body"


@given(text=balanced_text())
def test_group_body_returns_a_constructed_body(text: str) -> None:
    """A by-construction balanced group yields exactly its body."""
    assert group_body("{" + text + "}") == text, (
        "balanced text should be returned verbatim, nesting included"
    )


@given(text=balanced_text())
def test_group_end_covers_the_constructed_group(text: str) -> None:
    """The group end is one past the matching closing brace."""
    grouped = "{" + text + "}"

    assert _group_end(grouped) == len(grouped), (
        "the whole balanced group should be covered"
    )


def test_group_members_keeps_nested_members_whole() -> None:
    """A nested comma stays inside its member."""
    assert group_members("a,{b,c},d") == ["a", "{b,c}", "d"], (
        "top-level splitting must not split a nested group"
    )


def test_top_level_split_keeps_bracketed_members_whole() -> None:
    """A comma inside brackets does not split the member."""
    assert _top_level_split("a,(b,c),d") == ["a", "(b,c)", "d"], (
        "applied-attribute splitting must respect brackets"
    )


@given(text=PLAIN_TEXT)
def test_group_members_round_trips(text: str) -> None:
    """Rejoining the split members with commas reproduces the input."""
    assert ",".join(group_members(text)) == text, (
        "splitting at top-level commas should be lossless"
    )


@given(text=PLAIN_TEXT)
def test_group_members_never_returns_one_unless_no_top_level_comma(
    text: str,
) -> None:
    """A top-level comma produces at least two members."""
    members = group_members(text)

    assert (len(members) > 1) is _has_top_level_comma(text, "{}()"), (
        "the split count should follow the top-level commas"
    )


def test_matching_paren_returns_none_for_unbalanced_input() -> None:
    """An unclosed or absent parenthesis yields ``None``."""
    assert _matching_paren("(a", 0) is None, "an unclosed group is unbalanced"
    assert _matching_paren("plain", 0) is None, "no opening parenthesis exists"


@given(body=st.text(alphabet="abc", max_size=20))
def test_group_body_rejects_a_generated_unclosed_brace(body: str) -> None:
    """Opening a group without closing it yields ``None``.

    The body has no closing brace of its own, so the only ``}`` would be one
    the strategy did not generate; a parser that returned an unterminated body
    would fail here.
    """
    assert group_body("{" + body) is None, (
        "an opening brace with no closing brace is unbalanced"
    )


@given(body=st.text(alphabet="abc", max_size=20))
def test_matching_paren_rejects_a_generated_unclosed_paren(body: str) -> None:
    """Opening a parenthesis without closing it yields ``None``."""
    assert _matching_paren("(" + body, 0) is None, (
        "an opening parenthesis with no closing parenthesis is unbalanced"
    )


def test_matching_paren_skips_nested_groups() -> None:
    """A nested pair does not end the outer pair early."""
    assert _matching_paren("(a(b)c)", 0) == 6, (
        "the outer pair should close after the nested one"
    )


@given(body=st.text(alphabet="ab", max_size=20))
def test_matching_paren_finds_a_balanced_pair(body: str) -> None:
    """A balanced pair reports the closing index."""
    text = "(" + body + ")"

    assert _matching_paren(text, 0) == len(text) - 1, (
        "the closing parenthesis should be reported"
    )


@given(text=PLAIN_TEXT)
def test_top_level_split_round_trips(text: str) -> None:
    """Rejoining the split members with commas reproduces the input."""
    assert ",".join(_top_level_split(text)) == text, (
        "splitting applied attributes should be lossless"
    )


def _has_top_level_comma(text: str, brackets: str) -> bool:
    """Return whether *text* has a comma outside *brackets*.

    The two splitters track different bracket sets: ``group_members`` counts
    braces and parentheses, while ``_top_level_split`` also counts squares.

    Returns
    -------
    bool
        ``True`` when a comma sits outside every bracket in *brackets*.
    """
    depth = 0
    for char in text:
        match char:
            case "(" | "[" | "{" if char in brackets:
                depth += 1
            case ")" | "]" | "}" if char in brackets:
                depth -= 1
            case "," if depth == 0:
                return True
    return False


@given(text=PLAIN_TEXT)
def test_top_level_split_members_have_no_top_level_comma(text: str) -> None:
    """No member retains a bracket-free comma."""
    members = _top_level_split(text)

    assert not any(_has_top_level_comma(member, "{}()[]") for member in members), (
        "each split member should be free of top-level commas"
    )
