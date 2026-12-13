"""Resolve the paths a Rust use declaration imports.

The example checker asks whether an example imports the facade's prelude. A
use tree can nest groups, inherit the enclosing path, and begin at the crate
root, so the tree is parsed rather than matched textually. This module answers
that question; scanning the rest of the source for facade paths lives in
``rust_source_syntax``.
"""

import re

from rust_source_blanking import IDENTIFIER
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
    for match in _USE_START.finditer(code):
        end = code.find(";", match.end())
        tree = code[match.end() : None if end == -1 else end]
        if any(path[:2] == (root, "prelude") for path in _tree_paths(tree, ())):
            return True
    return False


def _tree_paths(tree: str, prefix: tuple[str, ...]) -> list[tuple[str, ...]]:
    """
    Return every leaf path of a use tree, resolved against *prefix*.

    Parameters
    ----------
    tree : str
        A use tree such as ``rstest_bdd::{prelude::*, given}``.
    prefix : tuple[str, ...]
        The resolved segments of the enclosing tree, if any.

    Returns
    -------
    list[tuple[str, ...]]
        Each imported path's segments. An alias is dropped, a glob contributes
        its parent path, and a leading ``::`` resets the path to absolute. A
        group member inherits its enclosing prefix, so a nested
        ``support::{Thing, rstest_bdd::x}`` yields ``support::rstest_bdd::x``.
    """
    tree = tree.strip()
    if tree.startswith("::"):
        prefix = ()
        tree = tree[2:].lstrip()
    if tree.startswith("{"):
        return _group_paths(tree, prefix)
    return _member_paths(tree, prefix)


def alias_bindings(code: str) -> list[tuple[tuple[str, ...], str]]:
    """
    Return the local name every import leaf binds, with its resolved path.

    Parameters
    ----------
    code : str
        Rust source with comments and literals already blanked.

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
    for match in _BINDING_START.finditer(code):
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
    if rest.startswith("as "):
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
    alias = re.match(rf"as\s+(?:r#)?({IDENTIFIER})\b", rest)
    if alias is None:
        return []
    # `self` stands for the enclosing path, not a further segment.
    base = prefix if name == "self" else (*prefix, name)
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
    for match in _USE_START.finditer(code):
        end = code.find(";", match.end())
        tree = code[match.end() : None if end == -1 else end]
        if any(
            path[:2] == (root, "prelude") and path[-1] == "*"
            for path in _tree_paths(tree, ())
        ):
            return True
    return False


def _group_paths(tree: str, prefix: tuple[str, ...]) -> list[tuple[str, ...]]:
    """Return the leaf paths of a grouped use tree."""
    body = group_body(tree)
    if body is None:
        return []
    return [
        path for member in group_members(body) for path in _tree_paths(member, prefix)
    ]


def _member_paths(tree: str, prefix: tuple[str, ...]) -> list[tuple[str, ...]]:
    """Return the leaf paths of one ungrouped use-tree member."""
    if tree.startswith("*"):
        return [(*prefix, "*")]
    match = re.match(rf"(?:r#)?({IDENTIFIER})", tree)
    if match is None:
        return []
    rest = tree[match.end() :].lstrip()
    if not rest.startswith("::"):
        return [(*prefix, match.group(1))]
    return _tree_paths(rest[2:], (*prefix, match.group(1)))
