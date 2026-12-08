#!/usr/bin/env python3
"""Parse Rust sources into the public API surface checked for examples.

This module owns the text-level rules: how a ``///`` block attaches to an
item, how a ``pub use`` tree is flattened, how a local module or re-export is
resolved to the file that defines it, and which functions form the crate-root
surface. ``check_doc_examples.py`` owns the allowlist, the report, and the exit
codes.

A public API function is a non-``#[doc(hidden)]`` crate-root re-export that
resolves to a function, a locally-defined ``pub fn`` in a crate's ``lib.rs``,
or a procedural-macro entry point. Types, constants, and functions reachable
only through a module path are outside this surface.
"""

import re
import typing as typ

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
FENCE_RE = re.compile(r"^\s*(?:```|~~~)")


class UseTarget(typ.NamedTuple):
    """One item named by a ``use`` tree."""

    module: tuple[str, ...]
    name: str
    alias: str | None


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
    return any(FENCE_RE.match(line) for line in docs)


def split_top_level(text: str) -> list[str]:
    """Split *text* on commas that are not inside braces."""
    parts: list[str] = []
    current: list[str] = []
    depth = 0
    for character in text:
        match character:
            case "{":
                depth += 1
                current.append(character)
            case "}":
                depth -= 1
                current.append(character)
            case "," if depth == 0:
                parts.append("".join(current))
                current = []
            case _:
                current.append(character)
    parts.append("".join(current))
    return parts


def parse_use_leaf(element: str, prefix: tuple[str, ...]) -> UseTarget | None:
    """Parse one leaf of a ``use`` tree, returning ``None`` when it is empty."""
    body = element.strip()
    if not body:
        return None
    head, separator, alias_text = body.partition(" as ")
    segments = tuple(part.strip() for part in head.split("::") if part.strip())
    if not segments:
        return None
    alias = alias_text.strip() if separator else None
    return UseTarget(module=prefix + segments[:-1], name=segments[-1], alias=alias)


def parse_use_tree(text: str, prefix: tuple[str, ...] = ()) -> list[UseTarget]:
    """Parse a braced or plain ``use`` tree into its item targets."""
    targets: list[UseTarget] = []
    body = text.strip().rstrip(";").strip()
    if "{" not in body:
        leaf = parse_use_leaf(body, prefix)
        return [] if leaf is None else [leaf]
    head, _, rest = body.partition("{")
    braced = rest.rsplit("}", 1)[0]
    head_segments = tuple(part for part in head.strip().rstrip(":").split("::") if part)
    for element in split_top_level(braced):
        targets.extend(parse_use_tree(element, prefix + head_segments))
    return targets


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


def parse_source(path: Path) -> tuple[list[FunctionItem], list[ReExport]]:
    """Parse *path* into function definitions and public re-exports."""
    lines = path.read_text(encoding="utf-8").splitlines()
    functions: list[FunctionItem] = []
    reexports: list[ReExport] = []
    docs: list[str] = []
    attributes: list[str] = []
    index = 0
    while index < len(lines):
        stripped = lines[index].strip()
        if stripped.startswith("///"):
            docs.append(stripped[3:])
            index += 1
            continue
        if stripped.startswith("//"):
            index += 1
            continue
        if stripped.startswith("#["):
            attribute_lines, index = collect_attribute(lines, index)
            attributes.extend(attribute_lines)
            continue
        if not stripped:
            index += 1
            continue
        hidden = any(DOC_HIDDEN_RE.search(attribute) for attribute in attributes)
        name = function_name(stripped)
        if PREFIXED_USE_RE.match(stripped):
            index = parse_use_statement(
                reexports,
                lines,
                index,
                StatementContext(path=path, is_hidden=hidden),
            )
        elif name is not None:
            functions.append(
                FunctionItem(
                    path=path,
                    name=name,
                    docs=tuple(docs),
                    is_hidden=hidden,
                )
            )
            index += 1
        else:
            index += 1
        docs = []
        attributes = []
    return functions, reexports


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


def relative_base(
    crate_src: Path, source: Path, module: tuple[str, ...]
) -> tuple[Path, tuple[str, ...]]:
    """Return the base directory and remaining segments for a ``use`` path."""
    if module[:1] == ("crate",):
        return crate_src, module[1:]
    base = module_directory(source)
    remaining = module
    if remaining[:1] == ("self",):
        remaining = remaining[1:]
    while remaining[:1] == ("super",):
        base = base.parent
        remaining = remaining[1:]
    return base, remaining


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
        directory, segments = relative_base(
            crate_src, reexport.path, reexport.target.module
        )
        module = resolve_module(directory, segments)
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
            directory, segments = relative_base(
                crate_src, lib_file, reexport.target.module
            )
            module = resolve_module(directory, segments)
            if module is None:
                continue
            item = find_definition(crate_src, module, reexport.target.name)
            if item is not None:
                items[item.path, item.name] = item
    return list(items.values())


def identify(root: Path, item: FunctionItem) -> str:
    """Return the stable allowlist identity for *item*."""
    return f"{item.path.relative_to(root).as_posix()}:{item.name}"
