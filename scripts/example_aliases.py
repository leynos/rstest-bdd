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
from rust_source_syntax import (
    facade_members,
    group_body,
    group_members,
    is_path_start,
)
from rust_use_trees import imports_prelude_glob

if typ.TYPE_CHECKING:
    import collections.abc as cabc

# The grouped facade declaration, `use rstest_bdd::{self as bdd};`, where the
# member names `self` instead of repeating the crate.
GROUPED_SELF_ALIAS = re.compile(rf"^self\s+as\s+(?:r#)?({IDENTIFIER})\b")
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
    """Return the aliases *prefix* is bound to in *code*."""
    aliases = _direct_step_aliases(code, prefix, allow_qualified=False)
    for member in facade_members(code, prefix):
        match = GROUPED_SELF_ALIAS.match(member.strip())
        if match is not None:
            aliases.add(match.group(1))
    return aliases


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
    if any(imports_prelude_glob(code, prefix) for prefix in prefixes):
        # A glob import binds every name in the set, so a later
        # `use given as setup;` can rebind one the members never spell out.
        seed.update(names)
    return _closure(seed, lambda prefix: _rebindings(code, prefix, names))


def _rebindings(code: str, prefix: str, names: frozenset[str]) -> set[str]:
    """Return the names *prefix* can be rebound to, including in a group."""
    found = _direct_step_aliases(code, prefix, allow_qualified=True)
    for member in facade_members(code, prefix):
        found.update(_member_aliases(member, names))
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
    """Return the names *prefix*'s prelude module is imported under."""
    base = (
        rf"\b(?:use|extern\s+crate)(?=\s|\{{|::)\s*"
        rf"(?:::)?\s*(?:(?:\{{[^}}]*,\s*)|(?:\{{))?(?:::)?\s*"
        rf"(?:r#)?{re.escape(prefix)}"
    )
    renamed = (
        re.compile(
            base + r"\s*::\s*(?:\{[^}]*)?(?:r#)?prelude\s+as\s+"
            rf"(?:r#)?({IDENTIFIER})\b"
        ),
        re.compile(
            base + r"\s*::\s*(?:\{[^}]*)?(?:r#)?prelude\s*::\s*\{[^}]*"
            rf"\bself\s+as\s+(?:r#)?({IDENTIFIER})\b"
        ),
    )
    aliases = {
        match.group(1) for pattern in renamed for match in pattern.finditer(code)
    }
    if _imports_prelude_module(code, base) or _imports_prelude_self(code, base):
        # An unrenamed import binds the module under its own name, so a later
        # `use prelude::given as setup;` can rebind a step through it.
        aliases.add("prelude")
    return aliases


def _imports_prelude_self(code: str, base: str) -> bool:
    """Return whether *code* binds the prelude module via ``{self}``."""
    pattern = re.compile(
        base + r"\s*::\s*(?:\{[^}]*)?(?:r#)?prelude\s*::\s*\{\s*self\s*(?:,|\})"
    )
    return pattern.search(code) is not None


def _imports_prelude_module(code: str, base: str) -> bool:
    """Return whether *code* imports the prelude module without renaming it."""
    pattern = re.compile(base + r"\s*::\s*(?:\{[^}]*)?(?:r#)?prelude\s*(?:,|\}|;)")
    return pattern.search(code) is not None


def _direct_step_aliases(code: str, prefix: str, *, allow_qualified: bool) -> set[str]:
    """Return the names *prefix* is rebound to by a later use declaration.

    A facade alias must name the crate directly: a path through a local
    module, such as ``crate::support::rstest_bdd``, binds a different item. A
    step alias may be re-exported through a named module, so its chain is
    followed wherever it leads.

    Returns
    -------
    set[str]
        Every name the rebinding declares.
    """
    pattern = _rebinding_pattern(prefix, allow_qualified=allow_qualified)
    return {
        match.group(2)
        for match in pattern.finditer(code)
        if allow_qualified or is_path_start(code, match.start(1))
    }


def _rebinding_pattern(root_prefix: str, *, allow_qualified: bool) -> re.Pattern[str]:
    """Return the pattern that rebinds *root_prefix* to another name."""
    group = r"(?:(?:\{[^}]*,\s*)|(?:\{))?"
    qualifier = rf"(?:(?:r#)?{IDENTIFIER}\s*::\s*)*{group}" if allow_qualified else ""
    return re.compile(
        rf"\b(?:use|extern\s+crate)(?=\s|\{{|::)\s*"
        rf"(?:::)?\s*{group}(?:::)?\s*{qualifier}"
        rf"((?:r#)?{re.escape(root_prefix)})\s+as\s+"
        rf"(?:r#)?({IDENTIFIER})\b"
    )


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
