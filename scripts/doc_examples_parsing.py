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

from doc_examples_masking import brace_delta, mask_source
from doc_examples_use_tree import UseTarget, parse_use_tree

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

CRATES_DIR = "crates"
LIB_FILE_NAME = "lib.rs"

# `pub fn`, excluding `pub(crate) fn`, with any of the modifiers that may
# appear between `pub` and `fn` in the source this checker reads.
FUNCTION_RE = re.compile(
    r"^pub\s+(?:(?:const|async|unsafe|extern\s+\"[^\"]*\")\s+)*fn\s+([A-Za-z_]\w*)"
)
PREFIXED_USE_RE = re.compile(r"^pub\s+use\s+")
DOC_HIDDEN_RE = re.compile(r"#\[\s*doc\s*\(\s*hidden\s*\)\s*\]")
FENCE_RE = re.compile(r"^ {0,3}(?P<fence>`{3,}|~{3,})(?P<info>.*)$")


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
    """Return ``True`` when *docs* contains a fenced code block."""
    for line in docs:
        match = FENCE_RE.match(line)
        if match is None:
            continue
        if match.group("fence").startswith("`") and "`" in match.group("info"):
            # A backtick fence's info string cannot contain backticks. A line
            # such as ```value``` is an inline span, not an opening fence.
            continue
        return True
    return False


def collect_statement(lines: cabc.Sequence[str], start: int) -> tuple[str, int]:
    """Collect a ``use`` statement that may span lines, returning its text."""
    collected: list[str] = []
    index = start
    while index < len(lines):
        collected.append(lines[index].strip())
        index += 1
        if ";" in collected[-1]:
            break
    return " ".join(collected), index


def collect_attribute(lines: cabc.Sequence[str], start: int) -> tuple[list[str], int]:
    """Collect an attribute that may span lines, returning its text."""
    collected: list[str] = []
    index = start
    while index < len(lines):
        collected.append(lines[index].strip())
        index += 1
        if "]" in collected[-1]:
            break
    return collected, index


def parse_use_statement(
    reexports: list[ReExport],
    lines: cabc.Sequence[str],
    start: int,
    context: StatementContext,
) -> int:
    """Append re-exports from the statement at *start*, returning the next index."""
    statement, index = collect_statement(lines, start)
    use_tree = PREFIXED_USE_RE.sub("", statement, count=1)
    reexports.extend(
        ReExport(path=context.path, target=target, is_hidden=context.is_hidden)
        for target in parse_use_tree(use_tree)
    )
    return index


def function_name(line: str) -> str | None:
    """Return the name of a public function definition, if *line* is one."""
    match = FUNCTION_RE.match(line)
    return None if match is None else match.group(1)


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
        self.masked = mask_source(text).splitlines()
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
        hidden = any(DOC_HIDDEN_RE.search(attribute) for attribute in self.attributes)
        name = function_name(masked)
        if PREFIXED_USE_RE.match(masked):
            # Braces in a use tree select names; they do not open a block.
            self.index = parse_use_statement(
                self.reexports,
                self.lines,
                self.index,
                StatementContext(path=self.path, is_hidden=hidden),
            )
        else:
            self._record_function(name, hidden=hidden)
        self.docs = []
        self.attributes = []

    def _consume_documentation(self) -> bool:
        """Consume a doc comment, line comment, or attribute line."""
        original = self.lines[self.index].strip()
        if original.startswith("///"):
            self.docs.append(original[3:])
            self.index += 1
            return True
        if original.startswith("//"):
            self.index += 1
            return True
        if original.startswith("#["):
            attribute_lines, self.index = collect_attribute(self.lines, self.index)
            self.attributes.extend(attribute_lines)
            return True
        return False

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


def module_file(directory: Path, segment: str) -> Path | None:
    """Resolve one module segment beneath *directory* to its source file."""
    flat = directory / f"{segment}.rs"
    if flat.is_file():
        return flat
    nested = directory / segment / "mod.rs"
    return nested if nested.is_file() else None


def module_directory(path: Path) -> Path:
    """Return the directory in which *path*'s child modules live."""
    if path.stem in {"lib", "mod"}:
        return path.parent
    return path.parent / path.stem


def resolve_module(current: Path, segments: cabc.Sequence[str]) -> Path | None:
    """Resolve module *segments* relative to *current* to a source file."""
    directory = current
    resolved: Path | None = None
    for segment in segments:
        resolved = module_file(directory, segment)
        if resolved is None:
            return None
        directory = module_directory(resolved)
    return resolved


def module_file_for_directory(directory: Path, crate_src: Path) -> Path | None:
    """Return the source file that declares items in *directory*."""
    if directory == crate_src:
        return crate_src / LIB_FILE_NAME
    nested = directory / "mod.rs"
    if nested.is_file():
        return nested
    flat = directory.parent / f"{directory.name}.rs"
    return flat if flat.is_file() else None


def resolve_use_module(
    crate_src: Path, source: Path, module: tuple[str, ...]
) -> Path | None:
    """Resolve a ``use`` path to the file that owns the named item."""
    head = module[:1]
    if head == ("crate",):
        return _resolve_crate(crate_src, module[1:])
    if head == ("self",):
        return _resolve_self(source, module[1:])
    if head == ("super",):
        return _resolve_super(crate_src, source, module)
    return resolve_module(module_directory(source), module)


def _resolve_crate(crate_src: Path, remaining: tuple[str, ...]) -> Path | None:
    """Resolve a ``crate``-rooted path, whose empty tail is ``lib.rs``."""
    if not remaining:
        return crate_src / LIB_FILE_NAME
    return resolve_module(crate_src, remaining)


def _resolve_self(source: Path, remaining: tuple[str, ...]) -> Path | None:
    """Resolve a ``self``-rooted path, whose empty tail is *source*."""
    if not remaining:
        return source
    return resolve_module(module_directory(source), remaining)


def _resolve_super(
    crate_src: Path, source: Path, module: tuple[str, ...]
) -> Path | None:
    """Resolve a ``super``-rooted path, including a bare ``super``."""
    base = module_directory(source)
    remaining = module
    while remaining[:1] == ("super",):
        base = base.parent
        remaining = remaining[1:]
    if not remaining:
        return module_file_for_directory(base, crate_src)
    return resolve_module(base, remaining)


def find_definition(
    crate_src: Path,
    source: Path,
    requested_name: str,
    *,
    visited: set[tuple[Path, str]] | None = None,
) -> FunctionItem | None:
    """Find the local definition of *requested_name* reachable from *source*."""
    seen = visited if visited is not None else set()
    key = (source, requested_name)
    if key in seen:
        return None
    seen.add(key)
    functions, reexports = parse_source(source)
    for item in functions:
        if item.name == requested_name and not item.is_hidden:
            return item
    for reexport in reexports:
        name = reexport.target.alias or reexport.target.name
        if reexport.is_hidden or name != requested_name:
            continue
        module = resolve_use_module(crate_src, reexport.path, reexport.target.module)
        if module is None:
            continue
        item = find_definition(crate_src, module, reexport.target.name, visited=seen)
        if item is not None:
            return item
    return None


def public_api_functions(root: Path) -> list[FunctionItem]:
    """Collect the public API functions defined or re-exported at crate roots."""
    items: dict[tuple[Path, str], FunctionItem] = {}
    for lib_file in sorted(root.glob(f"{CRATES_DIR}/*/src/{LIB_FILE_NAME}")):
        crate_src = lib_file.parent
        functions, reexports = parse_source(lib_file)
        for item in functions:
            if not item.is_hidden:
                items[item.path, item.name] = item
        for reexport in reexports:
            if reexport.is_hidden:
                continue
            module = resolve_use_module(crate_src, lib_file, reexport.target.module)
            if module is None:
                continue
            item = find_definition(crate_src, module, reexport.target.name)
            if item is not None:
                items[item.path, item.name] = item
    return list(items.values())


def identify(root: Path, item: FunctionItem) -> str:
    """Return the stable allowlist identity for *item*."""
    return f"{item.path.relative_to(root).as_posix()}:{item.name}"
