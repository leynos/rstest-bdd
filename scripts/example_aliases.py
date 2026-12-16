"""Resolve the local names example steps are imported under.

A step attribute can be imported under another name: directly from the crate
root, inside a grouped use tree, through the prelude, or through a local alias
of the facade crate. Every such local name has to select the file for the
source policy, because otherwise a file using only the alias would be skipped.
This module collects those names; the policy decides what to report.
"""

import re
import typing as typ

from rust_attribute_syntax import STEP_NAMES
from rust_source_blanking import IDENTIFIER
from rust_source_syntax import facade_members, group_body, group_members
from rust_use_trees import alias_bindings

if typ.TYPE_CHECKING:
    import collections.abc as cabc

# A step attribute imported under its own name or another name, such as
# `use rstest_bdd::given;`, `use rstest_bdd::given as setup;`, or the grouped
# form. Seeding the plain name lets a later `use given as setup;` rebind it.
STEP_MEMBER = re.compile(
    rf"^(scenarios|scenario|given|when|then)\b"
    rf"(?:\s+as\s+(?:r#)?({IDENTIFIER}))?"
)
# The bulk macro is the only step name that may be invoked with ``!``.
SCENARIO_NAMES = frozenset(("scenarios",))


def facade_aliases(code: str, root_prefix: str) -> set[str]:
    """
    Return every local name *root_prefix* is imported under.

    Parameters
    ----------
    code : str
        Rust source with comments and literals already blanked.
    root_prefix : str
        The facade crate's name, such as ``rstest_bdd``.

    Returns
    -------
    set[str]
        Every alias that can stand for the facade, including aliases of
        aliases: ``use rstest_bdd as a; use a as b;`` yields both ``a`` and
        ``b``.
    """
    return _closure({root_prefix}, lambda prefix: _direct_aliases(code, prefix)) - {
        root_prefix
    }


def _direct_aliases(code: str, prefix: str) -> set[str]:
    """Return the aliases *prefix* binds directly, without a module path."""
    return {
        alias
        for path, alias in alias_bindings(code)
        if path == (prefix.removeprefix("r#"),)
    }


def imported_step_aliases(code: str, root_prefix: str) -> set[str]:
    """
    Return every local name a step attribute uses.

    Parameters
    ----------
    code : str
        Rust source with comments and literals already blanked.
    root_prefix : str
        The facade crate's name, such as ``rstest_bdd``.

    Returns
    -------
    set[str]
        The aliases declared through the crate root, a grouped use tree, the
        prelude, or a facade alias, including successive rebindings such as
        ``use setup as arrange;``.
    """
    return _aliases_for(code, root_prefix, STEP_NAMES)


def scenario_aliases(code: str, root_prefix: str) -> set[str]:
    """
    Return every local name the bulk ``scenarios!`` macro uses.

    Parameters
    ----------
    code : str
        Rust source with comments and literals already blanked.
    root_prefix : str
        The facade crate's name, such as ``rstest_bdd``.

    Returns
    -------
    set[str]
        The aliases of ``scenarios`` alone, so a local ``given!`` macro is not
        mistaken for the bulk macro. A prelude glob binds ``scenarios``, and a
        direct or renamed import is followed as in :func:`imported_step_aliases`.
    """
    return _aliases_for(code, root_prefix, SCENARIO_NAMES)


def _aliases_for(code: str, root_prefix: str, names: frozenset[str]) -> set[str]:
    """Return the local names *names* are imported under."""
    prefixes = _module_prefixes(code, root_prefix)
    seed = {
        alias
        for prefix in prefixes
        for member in facade_members(code, prefix)
        for alias in _member_aliases(member, names)
    }
    if _imports_prelude_glob(code, prefixes):
        # A glob import binds every name in the set, so a later
        # `use given as setup;` can rebind one the members never spell out.
        seed.update(names)
    return _closure(seed, lambda prefix: _rebindings(code, prefix, names))


def _rebindings(code: str, prefix: str, names: frozenset[str]) -> set[str]:
    """Return the names *prefix* can be rebound to, including in a group."""
    found = _qualified_step_aliases(code, prefix, names)
    for member in facade_members(code, prefix):
        found.update(_member_aliases(member, names))
    return found


def _qualified_step_aliases(code: str, prefix: str, names: frozenset[str]) -> set[str]:
    """Return step aliases bound through *prefix*, wherever the path starts.

    A step chain may run through a named module, as in
    ``use steps::setup as arrange;``, so the binding is matched on the name it
    rebinds rather than on the start of its path.

    Returns
    -------
    set[str]
        Every local name that rebinds *prefix* or one of *names*.
    """
    root = prefix.removeprefix("r#")
    found: set[str] = set()
    for path, alias in alias_bindings(code):
        if not path:
            continue
        rebinds_prefix = path[-1].removeprefix("r#") == root
        rebinds_member = path[:-1] == (root,) and path[-1].removeprefix("r#") in names
        if rebinds_prefix or rebinds_member:
            found.add(alias)
    return found


def _module_prefixes(code: str, root_prefix: str) -> set[str]:
    """Return every local name that can prefix the facade's modules."""
    return _closure(
        {root_prefix},
        lambda prefix: _direct_aliases(code, prefix) | _prelude_aliases(code, prefix),
    )


def _closure(seed: set[str], expand: cabc.Callable[[str], set[str]]) -> set[str]:
    """Return every name reachable from *seed* by repeated expansion."""
    names = set(seed)
    pending = list(seed)
    visited: set[str] = set()
    while pending:
        name = pending.pop()
        if name in visited:
            continue
        visited.add(name)
        for found in expand(name) - names:
            names.add(found)
            pending.append(found)
    return names


def _prelude_aliases(code: str, prefix: str) -> set[str]:
    """Return the names *prefix*'s prelude module is imported under.

    The bindings are read per leaf, so both members of
    ``use rstest_bdd::{prelude as p, prelude as q};`` are found, and interior
    paths such as ``rstest_bdd::steps::prelude`` are not mistaken for the
    prelude.

    Returns
    -------
    set[str]
        Every local name the prelude module is bound to.
    """
    root = prefix.removeprefix("r#")
    return {alias for path, alias in alias_bindings(code) if path == (root, "prelude")}


def _imports_prelude_glob(code: str, prefixes: set[str]) -> bool:
    """Return whether a glob imports *prefixes*' prelude.

    A glob reaches the prelude either directly, ``use rstest_bdd::prelude::*``
    or through a facade alias, or through a prelude-module alias,
    ``use rstest_bdd::prelude as p; use p::*;``. A selective import such as
    ``prelude::Slot`` binds one name and is not a glob.

    Returns
    -------
    bool
        ``True`` when a glob imports every name the prelude exports.
    """
    modules = _glob_modules(code, prefixes)
    return any(
        path and path[-1] == "*" and path[:-1] in modules
        for path, _ in alias_bindings(code)
    )


def _glob_modules(code: str, prefixes: set[str]) -> set[tuple[str, ...]]:
    """Return every module path a glob of the prelude may be written through."""
    roots = {prefix.removeprefix("r#") for prefix in prefixes}
    direct = {(root, "prelude") for root in roots}
    # A prelude alias may itself be rebound, as in
    # `use rstest_bdd::prelude as p; use p as q;`, so close the alias set over
    # the direct aliases before matching a glob.
    seeds = {alias for prefix in prefixes for alias in _prelude_aliases(code, prefix)}
    rebound = _closure(seeds, lambda name: _direct_aliases(code, name))
    return direct | {(alias,) for alias in rebound}


def _member_aliases(text: str, names: frozenset[str]) -> set[str]:
    """Return the aliases of *names* declared by one use-tree member."""
    member = _after_prelude(text.strip().removeprefix("r#"))
    if member is None:
        return set()
    if member.startswith("{"):
        return _group_aliases(member, names)
    return _declared_alias(member, names)


def _after_prelude(text: str) -> str | None:
    """Return the member below a ``prelude::`` prefix, or *text* itself."""
    if not text.startswith("prelude"):
        return text
    rest = text[len("prelude") :].lstrip()
    if not rest.startswith("::"):
        return None
    return rest[2:].lstrip().removeprefix("r#")


def _group_aliases(text: str, names: frozenset[str]) -> set[str]:
    """Return the aliases of *names* declared by a grouped member."""
    body = group_body(text)
    if body is None:
        return set()
    return {
        alias
        for member in group_members(body)
        for alias in _member_aliases(member, names)
    }


def _declared_alias(text: str, names: frozenset[str]) -> set[str]:
    """Return the alias of one of *names* a single member declares."""
    match = STEP_MEMBER.match(text)
    if match is None or match.group(1) not in names:
        return set()
    return {match.group(2) or match.group(1)}
