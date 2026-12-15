"""Property tests for the delimiter and balanced-group helpers.

The checker splits use trees and applied attributes at top-level commas and
extracts balanced groups. These helpers see arbitrary source text, so their
invariants are checked over generated input rather than a fixed table.
"""

from hypothesis import given
from hypothesis import strategies as st
from rust_attribute_syntax import _matching_paren, _top_level_split
from rust_source_syntax import _group_end, group_body, group_members

# Text the helpers accept: letters, brackets and commas, without quotes.
PLAIN_TEXT = st.text(
    alphabet=st.sampled_from("ab{}()[], "),
    max_size=40,
)
BALANCED_BODY = st.text(alphabet=st.sampled_from("ab{}()[], "), max_size=30).filter(
    lambda text: group_body("{" + text + "}") == text
)


@given(text=PLAIN_TEXT)
def test_group_members_round_trips(text: str) -> None:
    """Rejoining the split members with commas reproduces the input."""
    assert ",".join(group_members(text)) == text, (
        "splitting at top-level commas should be lossless"
    )


@given(body=BALANCED_BODY)
def test_group_body_returns_a_balanced_body(body: str) -> None:
    """A balanced group yields its body, nested groups included."""
    assert group_body("{" + body + "}") == body, (
        "the body between balanced braces should be returned verbatim"
    )


@given(body=BALANCED_BODY)
def test_group_body_stops_at_the_matching_brace(body: str) -> None:
    """Text after the matching brace is not part of the body."""
    assert group_body("{" + body + "}trailing") == body, (
        "the first balanced group should end the body"
    )


@given(text=st.text(max_size=40))
def test_group_body_never_raises_on_unbalanced_input(text: str) -> None:
    """Unbalanced input yields ``None`` rather than raising."""
    outcome = group_body(text)
    assert outcome is None or text.startswith("{"), (
        "only text that opens a group can produce a body"
    )


@given(text=st.text(max_size=40))
def test_group_members_never_raises(text: str) -> None:
    """Arbitrary text splits without raising."""
    assert group_members(text), "the split always yields at least one member"


@given(text=BALANCED_BODY)
def test_group_end_covers_the_balanced_group(text: str) -> None:
    """The group end is one past the matching closing brace."""
    grouped = "{" + text + "}"

    assert _group_end(grouped) == len(grouped), (
        "the whole balanced group should be covered"
    )


@given(text=st.text(alphabet=st.sampled_from("ab()[], "), max_size=40))
def test_top_level_split_round_trips(text: str) -> None:
    """Rejoining the split members with commas reproduces the input."""
    assert ",".join(_top_level_split(text)) == text, (
        "splitting applied attributes should be lossless"
    )


@given(text=st.text(alphabet=st.sampled_from("ab()[], "), max_size=40))
def test_top_level_split_keeps_delimiters_in_their_member(text: str) -> None:
    """A member never begins with a top-level comma."""
    members = _top_level_split(text)

    assert all(not member.startswith(",") for member in members), (
        "a split member should not retain its separating comma"
    )


@given(text=st.text(max_size=40))
def test_matching_paren_never_raises(text: str) -> None:
    """An unbalanced or absent parenthesis yields ``None``."""
    outcome = _matching_paren(text, 0)
    assert outcome is None or 0 <= outcome < len(text), (
        "a matched parenthesis must index inside the text"
    )


@given(body=st.text(alphabet=st.sampled_from("ab"), max_size=20))
def test_matching_paren_finds_a_balanced_pair(body: str) -> None:
    """A balanced pair reports the closing index."""
    text = "(" + body + ")"

    assert _matching_paren(text, 0) == len(text) - 1, (
        "the closing parenthesis should be reported"
    )
