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

from doc_examples_masking import brace_delta, mask_source_with_block_lines
from doc_examples_use_tree import UseTarget, parse_use_tree

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

CRATES_DIR = "crates"
LIB_FILE_NAME = "lib.rs"

# `pub fn`, excluding `pub(crate) fn`, with any of the modifiers that may
# appear between `pub` and `fn` in the source this checker reads.
FUNCTION_RE = re.compile(
    r"^pub\s+(?:(?:const|async|unsafe)\s+)*(?:extern\s+(?:\"[^\"]*\"\s+)?)?fn\s+"
    r"((?:r#)?[A-Za-z_]\w*)"
)
PREFIXED_USE_RE = re.compile(r"^pub\s+use\s+")
DOC_HIDDEN_RE = re.compile(r"#\[\s*doc\s*\(\s*hidden\s*\)\s*\]")
FENCE_RE = re.compile(r"^ {0,3}(?P<fence>`{3,}|~{3,})(?P<info>.*)$")
CLOSING_FENCE_RE = re.compile(r"^ {0,3}(?P<fence>`{3,}|~{3,})\s*$")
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


def has_fenced_example(docs: cabc.Sequence[str]) -> bool:
    """Return ``True`` when *docs* contains a complete fenced code block."""
    lines = list(docs)
    index = 0
    while index < len(lines):
        opening = FENCE_RE.match(lines[index])
        index += 1
        if opening is None:
            continue
        fence = opening.group("fence")
        if fence.startswith("`") and "`" in opening.group("info"):
            # A backtick fence's info string cannot contain backticks. A line
            # such as ```value``` is an inline span, not an opening fence.
            continue
        return _has_closing_fence(lines, index, fence)
    return False


def _has_closing_fence(lines: cabc.Sequence[str], start: int, opening: str) -> bool:
    """Return ``True`` when the fence opened by *opening* has a close."""
    character = opening[0]
    length = len(opening)
    for line in lines[start:]:
        closing = CLOSING_FENCE_RE.match(line)
        if closing is None:
            continue
        candidate = closing.group("fence")
        if candidate[0] == character and len(candidate) >= length:
            return True
    return False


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


def _after_attribute(line: str) -> str:
    """Return the text following an attribute's matching closing bracket."""
    remainder = line.lstrip()
    while remainder.startswith("#["):
        end = _attribute_end(remainder)
        if end is None:
            return ""
        remainder = remainder[end + 1 :].lstrip()
    return remainder


def _attribute_end(text: str) -> int | None:
    """Return the index of the bracket closing the attribute at *text*."""
    depth = 0
    for index, character in enumerate(text):
        match character:
            case "[":
                depth += 1
            case "]":
                depth -= 1
                if depth == 0:
                    return index
    return None


def _is_inline_item(text: str) -> bool:
    """Return ``True`` when *text* starts an item rather than punctuation."""
    return text.startswith(ITEM_PREFIXES) or FUNCTION_RE.match(text) is not None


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
        self.lines = text.splitlines()
        masked, self.block_lines = mask_source_with_block_lines(text)
        self.masked = masked.splitlines()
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
        name = function_name(masked)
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
            self._record_function(name, hidden=hidden)
        self.docs = []
        self.attributes = []

    def _consume_documentation(self) -> bool:
        """Consume a doc comment, line comment, or attribute line."""
        if self.index in self.block_lines and not self._masked_line().strip():
            # A ``///``-looking line inside an ordinary block comment is
            # comment content, not documentation for the next item.
            self.index += 1
            return True
        original = self.lines[self.index].strip()
        masked = self._masked_line().strip()
        if original.startswith("///"):
            self.docs.append(original[3:])
            self.index += 1
            return True
        if original.startswith("//"):
            self.index += 1
            return True
        if masked.startswith("#["):
            attribute_lines, self.index = collect_until(self.masked, self.index, "]")
            self.attributes.extend(attribute_lines)
            remainder = _after_attribute(" ".join(attribute_lines)).strip()
            if _is_inline_item(remainder):
                self._scan_inline_item(remainder)
                self.docs = []
                self.attributes = []
            return True
        return False

    def _scan_inline_item(self, text: str) -> None:
        """Record an item that follows an attribute on the same line."""
        hidden = DOC_HIDDEN_RE.search(" ".join(self.attributes)) is not None
        name = function_name(text)
        if name is not None:
            self.functions.append(
                FunctionItem(
                    path=self.path,
                    name=name,
                    docs=tuple(self.docs),
                    is_hidden=hidden,
                )
            )
            self.depth = max(0, self.depth + brace_delta(text))
            return
        if PREFIXED_USE_RE.match(text):
            if ";" not in text:
                continuation, self.index = collect_until(self.masked, self.index, ";")
                text = f"{text} {' '.join(continuation)}"
            use_tree = PREFIXED_USE_RE.sub("", text, count=1)
            self.reexports.extend(
                ReExport(path=self.path, target=target, is_hidden=hidden)
                for target in parse_use_tree(use_tree)
            )
            return
        # An attributed module, impl, or trait opens a block; its contents are
        # not module-scope items.
        self.depth = max(0, self.depth + brace_delta(text))

    def _record_function(self, name: str | None, *, hidden: bool) -> None:
        """Record a module-scope function and advance past its line."""
        if name is not None:
            self.functions.append(
                FunctionItem(
                    path=self.path,
                    name=name,
                    docs=tuple(self.docs),
                    is_hidden=hidden,
                )
            )
        self.depth = max(0, self.depth + brace_delta(self._masked_line()))
        self.index += 1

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
