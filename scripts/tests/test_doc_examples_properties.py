"""Property tests for the documentation example checker's text handling.

Two invariants resist example-based testing: masking must preserve the source's
length and line structure while blanking every literal or comment brace, and
use-tree flattening must agree with the text it parsed. Hypothesis drives both
over generated input. It also checks the checker's ordering and span invariants:
a glob import never displaces a name an explicit re-export or local item
reserves, whatever order the statements appear in; attribute spans keep
original and masked lines aligned; and brace depth returns to zero after a
balanced inline item.
"""

import tempfile
from pathlib import Path

from doc_examples_docs import attribute_spans
from doc_examples_masking import mask_source, mask_source_with_opaque_lines
from doc_examples_parsing import SourceScanner
from doc_examples_resolution import public_api_functions
from doc_examples_test_support import write_tree
from doc_examples_use_tree import UseTarget, parse_use_tree, split_top_level
from hypothesis import given, settings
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


def _surface_outcome(root: Path, order: list[str]) -> list[tuple[str, str]]:
    """Write one ordering of a crate's root statements and list its exports."""
    write_tree(
        root,
        {
            "crates/alpha/src/lib.rs": "pub mod api;\n",
            "crates/alpha/src/api.rs": (
                "pub fn reserved() {}\npub fn other() {}\npub fn chosen() {}\n"
            ),
            "crates/beta/src/lib.rs": "pub mod api;\n",
            "crates/beta/src/api.rs": "pub fn chosen() {}\n",
            "crates/demo/src/lib.rs": "\n".join(order) + "\n",
        },
    )
    return sorted(
        (item.name, item.path.relative_to(root).as_posix())
        for item in public_api_functions(root)
    )


def _chosen_statements(kind: str) -> list[str]:
    """Return the explicit and glob statements for *kind*.

    For the explicit case the glob also exposes `chosen` via alpha, so the
    explicit re-export must beat that competing definition. For the glob case
    only the glob exposes `other` alongside `chosen`.

    Returns
    -------
    list[str]
        The `pub use` statements that compete for `chosen`.
    """
    if kind == "explicit_reexport":
        return ["pub use beta::api::chosen;", "pub use alpha::api::*;"]
    return ["pub use alpha::api::*;", "pub use alpha::api::other;"]


def _shadow_statement(kind: str) -> str:
    """Return a root statement reserving the name the glob also supplies."""
    return {
        "hidden_reexport": "#[doc(hidden)] pub use alpha::api::reserved;",
        "hidden_local": "#[doc(hidden)] pub fn reserved() {}",
        "visible_local": "pub fn reserved() {}",
        "unresolved_reexport": "pub use missing::reserved;",
    }[kind]


EXPECTED_CHOSEN = {
    "explicit_reexport": "crates/beta/src/api.rs",
    "glob_reexport": "crates/alpha/src/api.rs",
}


@given(data=st.data())
@settings(deadline=None)
def test_glob_never_displaces_a_reserved_name(data: st.DataObject) -> None:
    """Re-export order never changes the full identities the surface exports."""
    shadow_kind = data.draw(
        st.sampled_from([
            "hidden_reexport",
            "hidden_local",
            "visible_local",
            "unresolved_reexport",
        ])
    )
    chosen_kind = data.draw(st.sampled_from(sorted(EXPECTED_CHOSEN)))
    statements = [*_chosen_statements(chosen_kind), _shadow_statement(shadow_kind)]
    first = data.draw(st.permutations(statements))
    second = data.draw(st.permutations(statements))

    with tempfile.TemporaryDirectory() as scratch:
        outcome = _surface_outcome(Path(scratch), first)
    with tempfile.TemporaryDirectory() as scratch:
        other_outcome = _surface_outcome(Path(scratch), second)

    assert outcome == other_outcome, (
        f"re-export order changed the surface: {outcome} vs {other_outcome}"
    )
    identities = dict(outcome)
    assert identities.get("chosen") == EXPECTED_CHOSEN[chosen_kind], (
        f"{chosen_kind} supplied the wrong identity: {identities.get('chosen')}"
    )
    assert "other" in identities, f"the glob re-export was lost: {outcome}"
    if shadow_kind == "visible_local":
        assert identities.get("reserved") == "crates/demo/src/lib.rs", (
            f"the local definition must win over the glob: {identities.get('reserved')}"
        )
    else:
        assert "reserved" not in identities, (
            f"a hidden or unresolved reservation was displaced: {identities}"
        )


@st.composite
def _doc_attributes(draw: st.DrawFn) -> tuple[list[str], list[str]]:
    """Build one attribute's source lines and the docs it must produce."""
    kind = draw(
        st.sampled_from(["raw", "concat", "bracket", "multibracket", "instring"])
    )
    if kind == "raw":
        prefix = draw(st.from_regex(r"[A-Za-z ]{0,8}", fullmatch=True))
        inner = draw(st.from_regex(r"[A-Za-z ]{1,8}", fullmatch=True))
        return [
            f'#[doc = r" {prefix}',
            f'{inner}"]',
        ], [f" {prefix}", inner]
    if kind == "concat":
        first = draw(st.from_regex(r"[A-Za-z ]{0,6}", fullmatch=True))
        second = draw(st.from_regex(r"[A-Za-z ]{1,6}", fullmatch=True))
        return [
            "#[doc = concat!(",
            f'    "{first}\n",',
            f'    "{second}"',
            ")]",
        ], [first, second]
    if kind == "bracket":
        # A literal bracket pair inside a string must not end the attribute.
        word = draw(st.from_regex(r"[A-Za-z ]{1,6}", fullmatch=True))
        return [
            f'#[doc = concat!(stringify!([header]), " {word}")]',
        ], [f" {word}"]
    if kind == "instring":
        # Brackets inside a string literal are masked and cannot end the attribute.
        word = draw(st.from_regex(r"[A-Za-z ]{1,6}", fullmatch=True))
        return [
            f'#[doc = concat!(" [{word}] ", "tail")]',
        ], [f" [{word}] tail"]
    # A multi-line stringify! whose inner bracket sits on a continuation line.
    word = draw(st.from_regex(r"[A-Za-z ]{1,6}", fullmatch=True))
    return [
        "#[doc = concat!(",
        "    stringify!([",
        "        header",
        "    ]),",
        f'    " {word}"',
        ")]",
    ], [f" {word}"]


def _assert_attribute_run(text: str, attrs: list[str], lines: list[str]) -> None:
    """Assert the attribute run's spans cover every attribute and end at its bracket."""
    run = mask_source("\n".join([*attrs, *lines]))
    spans = attribute_spans(run)
    assert len(spans) == len(attrs) + 1, (
        f"the run produced {len(spans)} spans for {len(attrs) + 1} attributes"
    )
    assert spans[-1][1] == len(run) - 1, (
        f"the span ended at {spans[-1][1]}, not the final bracket {len(run) - 1}"
    )


@given(data=st.data())
@settings(deadline=None)
def test_attribute_spans_keep_masked_and_original_lines_aligned(
    data: st.DataObject,
) -> None:
    """Every supported attribute form recovers its docs and aligned spans."""
    attribute_lines, expected = data.draw(_doc_attributes())
    offset = data.draw(st.integers(min_value=0, max_value=2))
    attrs = data.draw(
        st.lists(st.from_regex(r"#\[(?:inline|must_use)\]", fullmatch=True), max_size=2)
    )
    lines = [f"{' ' * offset}{line}" for line in attribute_lines]
    text = "\n".join([*attrs, *lines, "/// Doc.", "pub fn f() {}"]) + "\n"

    scanner = SourceScanner(Path("demo.rs"), text)
    functions, _ = scanner.scan()

    assert [f.name for f in functions] == ["f"], (
        f"the attributed function was not recovered: {functions}"
    )
    assert "Doc." in "\n".join(functions[0].docs), (
        f"the doc comment was not attached: {functions[0].docs!r}"
    )
    for fragment in expected:
        assert any(fragment in line for line in functions[0].docs), (
            f"documentation fragment {fragment!r} was lost: {functions[0].docs!r}"
        )
    assert len(scanner.masked) == len(scanner.lines), (
        "masked and original line counts diverged: "
        f"{len(scanner.masked)} != {len(scanner.lines)}"
    )
    assert all(
        len(masked) == len(original)
        for masked, original in zip(scanner.masked, scanner.lines, strict=True)
    ), "masked and original line offsets diverged"
    _assert_attribute_run(text, attrs, lines)


BRACE_CONTENT = st.text(
    alphabet=st.characters(blacklist_characters='"\\\n\r'), min_size=1, max_size=8
).map(lambda text: text if "{" in text or "}" in text else f"{text}}}")


@given(
    name=IDENTIFIERS,
    doc_body=st.text(alphabet=st.characters(blacklist_characters='"\n\r'), max_size=12),
    literal=BRACE_CONTENT,
    comment=BRACE_CONTENT,
)
@settings(deadline=None)
def test_brace_depth_tracks_a_block_opened_by_an_inline_item(
    name: str, doc_body: str, literal: str, comment: str
) -> None:
    """A block opened on an attributed line hides its contents and then closes."""
    # The generated string and comment each carry at least one brace, so raw
    # counting would close the function early and expose the nested item.
    text = (
        f'#[doc = r" {doc_body}"] pub fn {name}() {{ let _ = "{literal}";\n'
        "pub fn nested() {}\n"
        f"}} // {comment}\n"
        "pub fn after() {}\n"
    )

    scanner = SourceScanner(Path("demo.rs"), text)
    functions, _ = scanner.scan()

    assert scanner.depth == 0, (
        f"depth did not return to zero after the block closed: {scanner.depth}"
    )
    assert [f.name for f in functions] == [name, "after"], (
        f"the block's contents leaked into the surface: {[f.name for f in functions]}"
    )
