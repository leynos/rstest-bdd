"""Locate the attributes a Rust source applies, including through ``cfg_attr``.

The example source policy asks whether a source writes a scenario or step
attribute. Rust ignores whitespace between tokens, so the attribute may be
written bare, behind a path, or under an alias the source imported. A
``cfg_attr`` applies only the attributes after its predicate, and only when the
predicate holds; the predicate is not itself an attribute, and a nested
``cfg_attr`` has a predicate of its own. This module tells those apart so the
policy can select the right files.
"""

import re
import typing as typ

from rust_source_blanking import IDENTIFIER

if typ.TYPE_CHECKING:
    import collections.abc as cabc

# The step attributes the facade provides, whether they are imported by name
# or reached through the prelude.
STEP_NAMES = frozenset(("scenarios", "scenario", "given", "when", "then"))
# A scenario or step attribute, written bare or with any path prefix, so
# `#[given(...)]` and `#[rstest_bdd::given(...)]` both select the file. Rust
# ignores whitespace between tokens, so `#[ given(...)]` must select it too.
# An alias prefix such as `#[bdd::given(...)]` selects it as well; whether that
# alias reaches the facade is decided by the policy.
STEP_ATTRIBUTE_PATH = re.compile(
    rf"#\s*\[\s*(?:::)?\s*(?:(?:r#)?{IDENTIFIER}\s*::\s*)*(?:r#)?"
    r"(?:scenarios|scenario|given|when|then)\b(?!\s*::)"
)
# A conditional attribute call. Only the argument after the first top-level
# comma is applied; the predicate before it is not an attribute.
CFG_ATTR_CALL = re.compile(r"(?:r#)?cfg_attr\s*\(")
CFG_ATTR_START = re.compile(r"#\s*\[\s*" + CFG_ATTR_CALL.pattern)
# What may precede an attribute's final name: Rust ignores whitespace, so any
# path - raw identifiers included - may qualify the name.
_QUALIFIERS = rf"(?:(?:r#)?{IDENTIFIER}\s*::\s*)*(?:r#)?"
# The leading path of an applied attribute, before any argument list. The last
# segment is the attribute's name.
_ATTRIBUTE_PATH = re.compile(rf"\s*(?:::)?\s*({_QUALIFIERS}{IDENTIFIER})")


def writes_step_attribute(code: str, aliases: cabc.Iterable[str]) -> bool:
    """
    Return whether *code* applies a step attribute under any bound name.

    Parameters
    ----------
    code : str
        Rust source with comments and literals already blanked.
    aliases : cabc.Iterable[str]
        Every local name a step attribute was imported under, bare or behind a
        facade prefix. The facade's canonical names are always considered.

    Returns
    -------
    bool
        ``True`` when the source writes a bare or qualified step attribute
        directly, or applies one through ``cfg_attr``. A step name that appears
        only in a ``cfg_attr`` predicate does not count: the predicate is a
        condition, not an attribute.
    """
    if STEP_ATTRIBUTE_PATH.search(code) is not None:
        return True
    alias_list = list(aliases)
    if any(
        re.search(
            rf"#\s*\[\s*(?:::)?\s*{_QUALIFIERS}{re.escape(alias)}\b(?!\s*::)",
            code,
        )
        is not None
        for alias in alias_list
    ):
        return True
    names = STEP_NAMES | set(alias_list)
    return any(
        _attribute_name(attribute) in names for attribute in _applied_attributes(code)
    )


def _applied_attributes(code: str) -> list[str]:
    """Return the attribute path each ``cfg_attr`` in *code* applies."""
    paths: list[str] = []
    for match in CFG_ATTR_START.finditer(code):
        close = _matching_paren(code, match.end() - 1)
        if close is not None:
            paths.extend(_attribute_paths(code[match.end() : close]))
    return paths


def _attribute_paths(arguments: str) -> list[str]:
    """Return every attribute path a ``cfg_attr`` argument list applies."""
    _, *applied = _top_level_split(arguments)
    return [path for member in applied for path in _member_paths(member)]


def _member_paths(member: str) -> list[str]:
    """Return the attribute paths one applied ``cfg_attr`` member names."""
    text = member.strip()
    nested = CFG_ATTR_CALL.match(text)
    if nested is None:
        path = _leading_path(text)
        return [] if path is None else [path]
    close = _matching_paren(text, nested.end() - 1)
    if close is None:
        return []
    return _attribute_paths(text[nested.end() : close])


def _leading_path(text: str) -> str | None:
    """Return the attribute path *text* starts with, before any arguments."""
    match = _ATTRIBUTE_PATH.match(text)
    return match.group(1) if match else None


def _attribute_name(path: str) -> str | None:
    """Return the final segment of attribute *path* without a raw prefix."""
    name = path.rstrip().rsplit("::", 1)[-1].strip().removeprefix("r#")
    return name or None


def _matching_paren(code: str, open_index: int) -> int | None:
    """Return the index of the ``)`` matching *open_index*, if any."""
    depth = 0
    for index in range(open_index, len(code)):
        match code[index]:
            case "(":
                depth += 1
            case ")":
                depth -= 1
                if depth == 0:
                    return index
    return None


def _top_level_split(text: str) -> list[str]:
    """Split *text* at its top-level commas."""
    members: list[str] = []
    depth = 0
    start = 0
    for index, char in enumerate(text):
        match char:
            case "(" | "[" | "{":
                depth += 1
            case ")" | "]" | "}":
                depth -= 1
            case "," if depth == 0:
                members.append(text[start:index])
                start = index + 1
    members.append(text[start:])
    return members
