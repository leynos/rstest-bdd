#!/usr/bin/env python3
"""Parse Rust sources into the public API surface checked for examples.

This module owns the item-level rules: how a ``///`` block attaches to an
item, how a ``pub use`` statement becomes re-exports, how a local module or
re-export is resolved to the file that defines it, and which functions form the
crate-root surface. ``check_doc_examples.py`` owns the allowlist, the report,
and the exit codes.

A public API function is a non-``#[doc(hidden)]`` crate-root re-export that
resolves to a function, a locally-defined ``pub fn`` in a crate's ``lib.rs``,
or a procedural-macro entry point. Types, constants, and functions reachable
only through a module path are outside this surface.
"""

import re
import typing as typ

from doc_examples_docs import (
    after_attribute,
    doc_lines_from_attribute,
    is_outer_block_doc,
    outer_block_doc,
)
from doc_examples_docs import left_strip_lines as _left_strip_lines
from doc_examples_docs import split_lines as _split_lines
from doc_examples_masking import (
    brace_delta,
    mask_source,
    mask_source_with_opaque_lines,
)
from doc_examples_use_tree import UseTarget, parse_use_tree

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

# Workspace directories whose `*/src/lib.rs` files are crate roots.
WORKSPACE_CRATE_DIRS = ("crates", "examples")
LIB_FILE_NAME = "lib.rs"

# `pub fn`, excluding `pub(crate) fn`, with any of the modifiers that may
# appear between `pub` and `fn` in the source this checker reads.
FUNCTION_RE = re.compile(
    r"^pub\s+(?:(?:const|async|unsafe)\s+)*(?:extern\s+(?:\"[^\"]*\"\s+)?)?fn\s+"
    r"((?:r#)?[A-Za-z_]\w*)"
)
PREFIXED_USE_RE = re.compile(r"^pub\s+use\s+")
DOC_HIDDEN_RE = re.compile(r"#\[\s*doc\s*\(\s*hidden\s*\)\s*\]")
ITEM_PREFIXES = (
    "pub ",
    "fn ",
    "mod ",
    "impl ",
    "trait ",
    "extern ",
    "const ",
    "static ",
    "struct ",
    "enum ",
    "type ",
    "unsafe ",
    "async ",
)


class FunctionItem(typ.NamedTuple):
    """A function definition and the documentation attached to it."""

    path: Path
    name: str
    docs: tuple[str, ...]
    is_hidden: bool


class ReExport(typ.NamedTuple):
    """A public re-export declared by one source file."""

    path: Path
    target: UseTarget
    is_hidden: bool


class StatementContext(typ.NamedTuple):
    """The attribute state that applies to a ``pub use`` statement."""

    path: Path
    is_hidden: bool


def collect_until(
    lines: cabc.Sequence[str], start: int, terminator: str
) -> tuple[list[str], int]:
    """Collect lines through the first one containing *terminator*."""
    collected: list[str] = []
    index = start
    while index < len(lines):
        collected.append(lines[index].strip())
        index += 1
        if terminator in collected[-1]:
            break
    return collected, index


def parse_use_statement(
    reexports: list[ReExport],
    lines: cabc.Sequence[str],
    start: int,
    context: StatementContext,
) -> int:
    """Append re-exports from the statement at *start*, returning the next index."""
    collected, index = collect_until(lines, start, ";")
    use_tree = PREFIXED_USE_RE.sub("", " ".join(collected), count=1)
    reexports.extend(
        ReExport(path=context.path, target=target, is_hidden=context.is_hidden)
        for target in parse_use_tree(use_tree)
    )
    return index


def function_name(line: str) -> str | None:
    """Return the name of a public function definition, if *line* is one."""
    match = FUNCTION_RE.match(line)
    return None if match is None else match.group(1)


def _is_inline_item(text: str) -> bool:
    """Return ``True`` when *text* starts an item rather than punctuation."""
    return text.startswith(ITEM_PREFIXES) or FUNCTION_RE.match(text) is not None


def _needs_more_signature(text: str) -> bool:
    """Return ``True`` for a bare ``pub``/modifier prefix a later ``fn`` completes.

    A line like ``pub`` or ``pub async`` is the start of a function whose ``fn``
    is on a later line (the newline is whitespace). A line naming another item
    kind (``pub use``, ``pub mod``, ``pub struct``, …) does not qualify.

    Returns
    -------
    bool
        Whether the line is an incomplete prefix a later ``fn`` completes.
    """
    stripped = text.strip()
    if not stripped.startswith("pub") or "fn" in stripped:
        return False
    rest = stripped[3:].split()
    return all(part in {"const", "async", "unsafe", "extern"} for part in rest)


class SourceScanner:
    """Scan one Rust source file for module-scope functions and re-exports.

    Only items at the file's module scope are collected. A ``pub fn`` inside an
    inline module, an ``impl`` block, a trait, or a function body is not part of
    the module's public surface, and neither is a ``pub use`` inside such a
    block. Block depth is measured on masked text so braces in literals and
    comments do not change the scope.
    """

    def __init__(self, path: Path, text: str) -> None:
        """Create a scanner for *text*, which was read from *path*."""
        self.path = path
        # Split on `\n` only: the masker counts lines by `\n`, and other
        # characters `str.splitlines` breaks on (form feed, U+2028) would leave
        # the original and masked index spaces misaligned.
        self.lines = _split_lines(text)
        masked, opaque = mask_source_with_opaque_lines(text)
        self.comment_lines = opaque.comment
        self.literal_lines = opaque.literal
        self.comment_start_lines = opaque.comment_start
        self.masked = _split_lines(masked)
        self.functions: list[FunctionItem] = []
        self.reexports: list[ReExport] = []
        self.docs: list[str] = []
        self.attributes: list[str] = []
        self.depth = 0
        self.index = 0

    def scan(self) -> tuple[list[FunctionItem], list[ReExport]]:
        """Scan the file.

        Returns
        -------
        tuple[list[FunctionItem], list[ReExport]]
            Module-scope functions and public re-exports declared in the file.
        """
        while self.index < len(self.lines):
            if self.depth > 0:
                self._advance_block()
            else:
                self._scan_top_level()
        return self.functions, self.reexports

    def _advance_block(self) -> None:
        """Consume one line inside a block and track its closing brace."""
        self.depth = max(0, self.depth + brace_delta(self._masked_line()))
        self.docs = []
        self.attributes = []
        self.index += 1

    def _scan_top_level(self) -> None:
        """Consume one line at module scope."""
        if self._consume_documentation():
            return
        masked = self._masked_line().strip()
        if not masked:
            self.index += 1
            return
        hidden = DOC_HIDDEN_RE.search(" ".join(self.attributes)) is not None
        # Join a bare `pub`/modifier prefix with following lines: a newline
        # between `pub` and `fn` is whitespace, not an item boundary.
        signature = masked
        lookahead = 1
        while _needs_more_signature(signature) and self.index + lookahead < len(
            self.masked
        ):
            signature = f"{signature} {self.masked[self.index + lookahead].strip()}"
            lookahead += 1
        name = function_name(signature)
        if PREFIXED_USE_RE.match(masked):
            # Braces in a use tree select names; they do not open a block.
            # Masked lines make comments inside the tree act as whitespace.
            self.index = parse_use_statement(
                self.reexports,
                self.masked,
                self.index,
                StatementContext(path=self.path, is_hidden=hidden),
            )
        else:
            self._record_function(name, hidden=hidden, consumed=lookahead)
        self.docs = []
        self.attributes = []

    def _consume_documentation(self) -> bool:
        """Consume a doc comment, line comment, or attribute line."""
        original = self.lines[self.index].strip()
        if self._consume_opaque_span(original):
            return True
        if original.startswith("///") and not original.startswith("////"):
            # Exactly three slashes documents the item; `////` is a plain
            # comment, the same class as the `/***` block-comment case.
            self.docs.append(original[3:])
        if original.startswith("//"):
            self.index += 1
            return True
        if self._masked_line().strip().startswith("#["):
            return self._consume_attribute()
        return False

    def _consume_opaque_span(self, original: str) -> bool:
        """Consume a line that is literal or block-comment content, if so.

        Returns
        -------
        bool
            Whether the current line was inside a literal, an outer block doc
            (also consumed here), or an ordinary block comment.
        """
        if self.index in self.literal_lines:
            self.index += 1
            return True
        if self.index in self.comment_start_lines and is_outer_block_doc(original):
            return self._consume_block_docs()
        if self._is_comment_content():
            self.index += 1
            return True
        return False

    def _is_comment_content(self) -> bool:
        """Return whether the line is a non-blank line inside a block comment."""
        return self.index in self.comment_lines and not self._masked_line().strip()

    def _consume_block_docs(self) -> bool:
        """Consume a ``/** ... */`` block and append its documentation text."""
        block = outer_block_doc(self.lines, self.index)
        self.docs.extend(block.lines)
        # Skip the closing line so a multiline `pub use` starts on the next one.
        self.index = block.end + 1
        remainder = block.remainder.strip()
        if remainder:
            self._scan_inline_item(remainder, mask_source(remainder))
            self.docs = []
            self.attributes = []
        return True

    def _consume_attribute(self) -> bool:
        """Consume an attribute, keeping documentation and hidden state."""
        masked, original = self._collect_attribute()
        self.attributes.extend(masked.splitlines())
        self.docs.extend(doc_lines_from_attribute(original, masked))
        remainder = after_attribute(masked).strip()
        if _is_inline_item(remainder):
            self._scan_inline_item(remainder)
            self.docs = []
            self.attributes = []
        return True

    def _collect_attribute(self) -> tuple[str, str]:
        """Return the leading attribute run's masked and original text.

        The run continues until the bracket depth returns to zero, so an inner
        ``]`` (as in ``stringify!([x])``) cannot end the attribute early, and
        consecutive attributes on the same or following lines are all captured.
        Both spans are joined from the same raw lines, so masking preserving
        line lengths keeps character offsets identical between them.

        Returns
        -------
        tuple[str, str]
            The masked and original attribute text, offset-aligned.
        """
        start = self.index
        depth = 0
        end = start
        while end < len(self.masked):
            line = self.masked[end]
            depth += line.count("[") - line.count("]")
            end += 1
            if depth <= 0:
                break
        masked = _left_strip_lines(self.masked[start:end])
        original = _left_strip_lines(self.lines[start:end])
        self.index = end
        return masked, original

    def _scan_inline_item(self, text: str, masked: str | None = None) -> None:
        """Record an item that shares a line with an attribute or block doc.

        *text* is the original remainder, used for the function name and a
        ``use`` tree; *masked* is the same region with literals blanked, used
        to count block braces so a brace in a string cannot change the depth.
        """
        hidden = DOC_HIDDEN_RE.search(" ".join(self.attributes)) is not None
        brace_text = text if masked is None else masked
        name = function_name(text.strip())
        if name is not None:
            self.functions.append(
                FunctionItem(
                    path=self.path,
                    name=name,
                    docs=tuple(self.docs),
                    is_hidden=hidden,
                )
            )
            self.depth = max(0, self.depth + brace_delta(brace_text))
            return
        if PREFIXED_USE_RE.match(text):
            self._record_inline_use(text, hidden=hidden)
            return
        # An attributed module, impl, or trait opens a block; its contents are
        # not module-scope items.
        self.depth = max(0, self.depth + brace_delta(brace_text))

    def _record_inline_use(self, text: str, *, hidden: bool) -> None:
        """Record the re-exports of an inline ``pub use`` statement."""
        if ";" not in text:
            continuation, self.index = collect_until(self.masked, self.index, ";")
            text = f"{text} {' '.join(continuation)}"
        use_tree = PREFIXED_USE_RE.sub("", text, count=1)
        self.reexports.extend(
            ReExport(path=self.path, target=target, is_hidden=hidden)
            for target in parse_use_tree(use_tree)
        )

    def _record_function(
        self, name: str | None, *, hidden: bool, consumed: int = 1
    ) -> None:
        """Record a module-scope function and advance past its declaration."""
        if name is not None:
            self.functions.append(
                FunctionItem(
                    path=self.path,
                    name=name,
                    docs=tuple(self.docs),
                    is_hidden=hidden,
                )
            )
        # Count braces over every masked line the joined signature spans.
        span = self.masked[self.index : self.index + consumed]
        self.depth = max(0, self.depth + sum(brace_delta(line) for line in span))
        self.index += consumed

    def _masked_line(self) -> str:
        """Return the masked text of the current line."""
        return self.masked[self.index] if self.index < len(self.masked) else ""


def parse_source(path: Path) -> tuple[list[FunctionItem], list[ReExport]]:
    """Parse *path* into module-scope functions and public re-exports.

    Returns
    -------
    tuple[list[FunctionItem], list[ReExport]]
        Module-scope functions and public re-exports declared in the file.
    """
    return SourceScanner(path, path.read_text(encoding="utf-8")).scan()
