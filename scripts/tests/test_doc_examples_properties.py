"""Property tests for the documentation example checker's text handling.

Two invariants resist example-based testing: masking must preserve the source's
length and line structure while blanking every literal or comment brace, and
use-tree flattening must agree with the text it parsed. Hypothesis drives both
over generated input.
"""

from doc_examples_masking import mask_source, mask_source_with_opaque_lines
from doc_examples_use_tree import UseTarget, parse_use_tree, split_top_level
from hypothesis import given
from hypothesis import strategies as st

IDENTIFIERS = st.from_regex(r"[A-Za-z_][A-Za-z0-9_]{0,8}", fullmatch=True)
UNIQUE_NAMES = st.lists(IDENTIFIERS, unique=True, min_size=1, max_size=4)


@given(st.text())
def test_mask_source_preserves_length_and_newlines(text: str) -> None:
    """Masking replaces characters in place, so offsets and lines survive."""
    masked = mask_source(text)

    assert len(masked) == len(text), "masking must not change the source length"
    assert masked.count("\n") == text.count("\n"), (
        "masking must preserve every line break"
    )


@given(
    before=st.text(alphabet=st.characters(blacklist_characters="\"/\\'"), max_size=40),
    body=st.text(alphabet=st.characters(blacklist_characters='"\\')),
    after=st.text(alphabet=st.characters(blacklist_characters="\"/\\'"), max_size=40),
)
def test_mask_source_reports_every_literal_line(
    before: str, body: str, after: str
) -> None:
    """Each line that opens inside a multi-line literal is reported."""
    text = f'{before}"{body}"{after}'

    _, opaque = mask_source_with_opaque_lines(text)

    first = text.count("\n", 0, text.index('"')) + 1
    last = text.count("\n", 0, text.rindex('"'))
    expected = set(range(first, last + 1))
    assert expected <= opaque.literal, (
        f"literal lines were not reported: expected {expected}, got {opaque.literal}"
    )


@given(st.text(alphabet=st.characters(blacklist_characters='"\n\\')))
def test_mask_source_blanks_a_string_literal(content: str) -> None:
    """Braces inside a string literal never reach the masked text."""
    masked = mask_source(f'"{content}"')

    assert "{" not in masked, f"a literal brace survived masking: {masked!r}"
    assert "}" not in masked, f"a literal brace survived masking: {masked!r}"


@given(st.text(alphabet=st.characters(blacklist_characters="\n")))
def test_mask_source_blanks_a_line_comment(content: str) -> None:
    """Braces and code lookalikes inside a line comment are blanked."""
    masked = mask_source(f"// {content}\npub fn f() {{}}")
    comment_line, function_line = masked.split("\n", 1)

    assert not comment_line.strip(), (
        f"comment content survived masking: {comment_line!r}"
    )
    assert function_line == "pub fn f() {}", (
        f"code after the comment was altered: {function_line!r}"
    )


@given(st.text())
def test_split_top_level_round_trips(text: str) -> None:
    """Rejoining the split parts reproduces the input exactly."""
    parts = split_top_level(text)

    assert ",".join(parts) == text, f"split lost text: {parts!r}"


@given(st.lists(IDENTIFIERS, min_size=1, max_size=4))
def test_parse_use_tree_keeps_plain_paths(segments: list[str]) -> None:
    """A plain path flattens to its module segments and final name."""
    targets = parse_use_tree("::".join(segments))

    assert targets == [UseTarget(tuple(segments[:-1]), segments[-1], None)], (
        f"plain path flattened incorrectly: {targets}"
    )


@given(
    prefix=st.lists(IDENTIFIERS, min_size=1, max_size=3),
    names=UNIQUE_NAMES,
)
def test_parse_use_tree_expands_a_braced_tree(
    prefix: list[str], names: list[str]
) -> None:
    """Every name in a braced tree carries the shared module prefix."""
    text = f"{'::'.join(prefix)}::{{{', '.join(names)}}}"

    targets = parse_use_tree(text)

    assert targets == [
        UseTarget(module=tuple(prefix), name=name, alias=None) for name in names
    ], f"braced tree flattened incorrectly: {targets}"


@given(st.text(alphabet=st.characters(blacklist_characters="\\\n"), max_size=40))
def test_decode_leaves_plain_text_unchanged(text: str) -> None:
    """With no backslash, the decoder returns its input verbatim."""
    from doc_examples_docs import _decode

    assert _decode(text) == text, "a backslash-free string must decode unchanged"


# Prose lines must not open a fence: a generated "~~~~" or "```" would be a
# fence opener rather than the prose the property intends.
PROSE_LINE = st.text(
    alphabet=st.characters(
        blacklist_categories=("Zl", "Zp"), blacklist_characters="`~\n\r"
    ),
    max_size=40,
)


@given(PROSE_LINE)
def test_has_fenced_example_is_independent_of_a_leading_trailing_line(
    text: str,
) -> None:
    """Adding a non-fence line outside a block does not change the verdict."""
    from doc_examples_fences import has_fenced_example

    block = (" ```rust", " code", " ```")
    assert has_fenced_example(block) is True, "a plain block is an example"
    assert has_fenced_example((text, *block)) == has_fenced_example(block), (
        "a leading prose line must not change fenced-example detection"
    )
    assert has_fenced_example((*block, text)) == has_fenced_example(block), (
        "a trailing prose line must not change fenced-example detection"
    )


@given(PROSE_LINE)
def test_an_unclosed_tilde_fence_swallows_a_later_backtick_block(text: str) -> None:
    """An unclosed opener consumes the rest of the docs, as Markdown does."""
    from doc_examples_fences import has_fenced_example

    block = (" ```rust", " code", " ```")
    assert has_fenced_example(("~~~~", text, *block)) is False, (
        "an unclosed tilde fence must not expose a later backtick block"
    )
