"""Resolve the local names example steps are imported under.

A step attribute can be imported under another name: directly from the crate
root, inside a grouped use tree, through the prelude, or through a local alias
of the facade crate. Every such local name has to select the file for the
source policy, because otherwise a file using only the alias would be skipped.
This module collects those names; the policy decides what to report.
"""

import re

from rust_source_syntax import facade_members, group_body, group_members

# The grouped facade declaration, `use rstest_bdd::{self as bdd};`, where the
# member names `self` instead of repeating the crate.
GROUPED_SELF_ALIAS = re.compile(r"^self\s+as\s+([A-Za-z_][A-Za-z0-9_]*)\b")
# A step attribute imported under its own name or another name, such as
# `use rstest_bdd::given;`, `use rstest_bdd::given as setup;`, or the grouped
# form. Seeding the plain name lets a later `use given as setup;` rebind it.
STEP_MEMBER = re.compile(
    r"^(scenarios|scenario|given|when|then)\b"
    r"(?:\s+as\s+([A-Za-z_][A-Za-z0-9_]*))?"
)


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
    aliases = _direct_aliases(code, root_prefix)
    pending = list(aliases)
    visited = {root_prefix}
    while pending:
        prefix = pending.pop()
        if prefix in visited:
            continue
        visited.add(prefix)
        for alias in _direct_aliases(code, prefix):
            if alias not in aliases:
                aliases.add(alias)
                pending.append(alias)
    return aliases


def _direct_aliases(code: str, prefix: str) -> set[str]:
    """Return the aliases *prefix* is bound to in *code*."""
    aliases = {match.group(1) for match in _facade_alias_pattern(prefix).finditer(code)}
    for member in facade_members(code, prefix):
        match = GROUPED_SELF_ALIAS.match(member.strip())
        if match is not None:
            aliases.add(match.group(1))
    return aliases


def imported_step_aliases(code: str, root_prefix: str) -> set[str]:
    """
    Return every local name a step attribute or the bulk macro uses.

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
    prefixes = _module_prefixes(code, root_prefix)
    aliases = {
        alias
        for prefix in prefixes
        for member in facade_members(code, prefix)
        for alias in _step_aliases_in(member)
    }
    pending = list(aliases)
    visited: set[str] = set()
    while pending:
        prefix = pending.pop()
        if prefix in visited:
            continue
        visited.add(prefix)
        found = _direct_step_aliases(code, prefix)
        for member in facade_members(code, prefix):
            found.update(_step_aliases_in(member))
        for alias in found - aliases:
            aliases.add(alias)
            pending.append(alias)
    return aliases


def _module_prefixes(code: str, root_prefix: str) -> set[str]:
    """Return every local name that can prefix the facade's modules."""
    prefixes = {root_prefix}
    pending = [root_prefix]
    while pending:
        prefix = pending.pop()
        found = _direct_aliases(code, prefix) | _prelude_aliases(code, prefix)
        for alias in found - prefixes:
            prefixes.add(alias)
            pending.append(alias)
    return prefixes


def _prelude_aliases(code: str, prefix: str) -> set[str]:
    """Return the names *prefix*'s prelude module is imported under."""
    pattern = re.compile(
        rf"\b(?:use|extern\s+crate)\s+(?:\{{[^}}]*)?(?:::)?\s*"
        rf"{re.escape(prefix)}\s*::\s*(?:\{{[^}}]*)?prelude\s+as\s+"
        r"([A-Za-z_][A-Za-z0-9_]*)\b"
    )
    return {match.group(1) for match in pattern.finditer(code)}


def _direct_step_aliases(code: str, prefix: str) -> set[str]:
    """Return the names *prefix* is rebound to by a later use declaration."""
    pattern = re.compile(
        rf"\b(?:use|extern\s+crate)\s+(?:\{{[^}}]*)?(?:::)?\s*"
        rf"{re.escape(prefix)}\s+as\s+([A-Za-z_][A-Za-z0-9_]*)\b"
    )
    return {match.group(1) for match in pattern.finditer(code)}


def _facade_alias_pattern(root_prefix: str) -> re.Pattern[str]:
    """Return the direct facade-alias pattern for *root_prefix*."""
    return re.compile(
        rf"\b(?:use|extern\s+crate)\s+(?:\{{[^}}]*)?(?:::)?\s*"
        rf"{re.escape(root_prefix)}\s+as\s+([A-Za-z_][A-Za-z0-9_]*)\b"
    )


def _step_aliases_in(text: str) -> set[str]:
    """Return the step aliases declared by one use-tree member."""
    text = text.strip()
    if text.startswith("prelude"):
        rest = text[len("prelude") :].lstrip()
        if not rest.startswith("::"):
            return set()
        text = rest[2:].lstrip()
    if text.startswith("{"):
        body = group_body(text)
        if body is None:
            return set()
        return {
            alias
            for member in group_members(body)
            for alias in _step_aliases_in(member)
        }
    match = STEP_MEMBER.match(text)
    if match is None:
        return set()
    return {match.group(2) or match.group(1)}
