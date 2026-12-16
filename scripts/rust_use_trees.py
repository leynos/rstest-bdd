"""Resolve the paths a Rust use declaration imports.

The example checker asks whether an example imports the facade's prelude. A
use tree can nest groups, inherit the enclosing path, and begin at the crate
root, so the tree is parsed rather than matched textually. This module answers
that question; scanning the rest of the source for facade paths lives in
``rust_source_syntax``.
"""

import re

from rust_source_blanking import IDENTIFIER, IDENTIFIER_END
from rust_source_syntax import group_body, group_members

# The start of a use declaration. A use tree ends at the next semicolon; its
# groups use commas, so no inner semicolon can cut the tree short.
_USE_START = re.compile(r"(?<![#\w])use(?=\s|\{|::)")
# A binding declaration: a use tree, or an `extern crate` renaming.
_BINDING_START = re.compile(r"(?<![#\w])(?:use|extern\s+crate)(?=\s|\{|::)")


def reaches_prelude(code: str, root_prefix: str) -> bool:
    """
    Return whether *code* imports anything from *root_prefix*'s prelude.

    Parameters
    ----------
    code : str
        Rust source with comments and literals already blanked.
    root_prefix : str
        The crate root the paths are written against, such as
        ``rstest_bdd``.

    Returns
    -------
    bool
        ``True`` when a ``use`` declaration imports the prelude, directly or
        through any depth of grouped or absolute use tree. A qualified path
        outside a ``use`` declaration is not an import.
    """
    root = root_prefix.removeprefix("r#")
    return any(path[:2] == (root, "prelude") for path in _imported_paths(code))


def imports_prelude_glob(code: str, root_prefix: str) -> bool:
    """
    Return whether *code* glob-imports *root_prefix*'s prelude.

    Parameters
    ----------
    code : str
        Rust source with comments and literals already blanked.
    root_prefix : str
        The crate root the paths are written against, such as
        ``rstest_bdd``.

    Returns
    -------
    bool
        ``True`` only for a glob such as ``use rstest_bdd::prelude::*;``. A
        selective import such as ``use rstest_bdd::prelude::Slot;`` binds one
        name, not every name the prelude exports.
    """
    root = root_prefix.removeprefix("r#")
    return any(
        path[:2] == (root, "prelude") and path[-1] == "*"
        for path in _imported_paths(code)
    )


def _imported_paths(code: str) -> list[tuple[str, ...]]:
    """Return the resolved path of every use-declaration leaf."""
    return [path for path, _ in alias_bindings(code, declarations=_USE_START)]


def alias_bindings(
    code: str, *, declarations: re.Pattern[str] = _BINDING_START
) -> list[tuple[tuple[str, ...], str]]:
    """
    Return the local name every import leaf binds, with its resolved path.

    Parameters
    ----------
    code : str
        Rust source with comments and literals already blanked.
    declarations : re.Pattern[str]
        The declarations to read. The default covers ``use`` and
        ``extern crate``; a caller interested only in imports can pass the
        narrower use pattern.

    Returns
    -------
    list[tuple[tuple[str, ...], str]]
        Each leaf's resolved path segments and the local name it binds. A
        grouped member inherits its enclosing prefix, so
        ``use {support::{Thing, rstest_bdd as helper}}`` yields
        ``(("support", "Thing"), "Thing")`` and
        ``(("support", "rstest_bdd"), "helper")``. A glob binds ``*``.
    """
    bindings: list[tuple[tuple[str, ...], str]] = []
    for match in declarations.finditer(code):
        end = code.find(";", match.end())
        tree = code[match.end() : None if end == -1 else end]
        bindings.extend(_leaf_bindings(tree, ()))
    return bindings


def _leaf_bindings(
    tree: str, prefix: tuple[str, ...]
) -> list[tuple[tuple[str, ...], str]]:
    """Return the bindings of one use-tree member under *prefix*."""
    tree = tree.strip()
    if tree.startswith("::"):
        prefix = ()
        tree = tree[2:].lstrip()
    if tree.startswith("{"):
        return _group_bindings(tree, prefix)
    if tree.startswith("*"):
        return [((*prefix, "*"), "*")]
    match = re.match(rf"(?:r#)?({IDENTIFIER})", tree)
    if match is None:
        return []
    name = match.group(1)
    rest = tree[match.end() :].lstrip()
    if re.match(r"as\s", rest):
        return _renamed_binding(name, rest, prefix)
    return _named_binding(name, rest, prefix)


def _group_bindings(
    tree: str, prefix: tuple[str, ...]
) -> list[tuple[tuple[str, ...], str]]:
    """Return the bindings of every member of a grouped use tree."""
    body = group_body(tree)
    if body is None:
        return []
    return [
        binding
        for member in group_members(body)
        for binding in _leaf_bindings(member, prefix)
    ]


def _renamed_binding(
    name: str, rest: str, prefix: tuple[str, ...]
) -> list[tuple[tuple[str, ...], str]]:
    """Return the binding declared by an ``as`` clause after *name*."""
    alias = re.match(rf"as\s+(?:r#)?({IDENTIFIER}){IDENTIFIER_END}", rest)
    if alias is None:
        return []
    # `self` stands for the enclosing path, not a further segment. A bare
    # `extern crate self as x` has no enclosing path, so it is not a binding
    # the alias analysis can follow and must not produce an empty path.
    base = prefix if name == "self" else (*prefix, name)
    if not base:
        return []
    return [(base, alias.group(1))]


def _named_binding(
    name: str, rest: str, prefix: tuple[str, ...]
) -> list[tuple[tuple[str, ...], str]]:
    """Return the binding of *name*, following a further path if present."""
    if rest.startswith("::"):
        return _leaf_bindings(rest[2:], (*prefix, name))
    if name == "self":
        return [(prefix, prefix[-1])] if prefix else []
    return [((*prefix, name), name)]
