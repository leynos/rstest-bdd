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
