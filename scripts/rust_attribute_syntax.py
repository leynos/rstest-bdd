"""Locate the attributes a Rust source applies, including through ``cfg_attr``.

The example source policy asks whether a source writes a scenario or step
attribute. Rust ignores whitespace between tokens, so the attribute may be
written bare, behind a path, or under an alias the source imported. A
``cfg_attr`` applies its second argument only when the predicate holds; the
predicate before the comma is not itself an attribute. This module tells those
apart so the policy can select the right files.
"""

import re
import typing as typ

if typ.TYPE_CHECKING:
    import collections.abc as cabc

# A scenario or step attribute, written bare or with any path prefix, so
# `#[given(...)]` and `#[rstest_bdd::given(...)]` both select the file. Rust
# ignores whitespace between tokens, so `#[ given(...)]` must select it too.
# An alias prefix such as `#[bdd::given(...)]` selects it as well; whether that
# alias reaches the facade is decided by the policy.
STEP_ATTRIBUTE_PATH = re.compile(
    r"#\s*\[\s*(?:::)?\s*(?:(?:r#)?[A-Za-z_][A-Za-z0-9_]*\s*::\s*)*(?:r#)?"
    r"(?:scenarios|scenario|given|when|then)\b"
)
# The start of a conditional attribute. Only the arguments after the first
# top-level comma are applied; the predicate before it is not an attribute.
CFG_ATTR_START = re.compile(r"#\s*\[\s*cfg_attr\s*\(")
# What may stand between the bracket and an attribute name: Rust ignores
# whitespace, so any path - including a raw identifier - may qualify the name.
_QUALIFIERS = r"(?:(?:r#)?[A-Za-z_][A-Za-z0-9_]*\s*::\s*)*(?:r#)?"


def writes_step_attribute(code: str, aliases: cabc.Iterable[str]) -> bool:
    """
    Return whether *code* applies a step attribute under any bound name.

    Parameters
    ----------
    code : str
        Rust source with comments and literals already blanked.
    aliases : cabc.Iterable[str]
        Every local name a step attribute was imported under, bare or behind a
        facade prefix.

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
    applied = _applied_cfg_attr_arguments(code)
    for alias in aliases:
        pattern = rf"{_QUALIFIERS}{re.escape(alias)}\b"
        if re.search(rf"#\s*\[\s*(?:::)?\s*{pattern}", code) is not None:
            return True
        if any(re.search(pattern, text) is not None for text in applied):
            return True
    return False


def _applied_cfg_attr_arguments(code: str) -> list[str]:
    """Return the attribute arguments applied by each ``cfg_attr``."""
    applied: list[str] = []
    for match in CFG_ATTR_START.finditer(code):
        close = _matching_paren(code, match.end() - 1)
        if close is None:
            continue
        comma = _top_level_comma(code[match.end() : close])
        if comma is not None:
            applied.append(code[match.end() + comma + 1 : close])
    return applied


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


def _top_level_comma(text: str) -> int | None:
    """Return the first comma outside brackets, if any."""
    depth = 0
    for index, char in enumerate(text):
        match char:
            case "(" | "[" | "{":
                depth += 1
            case ")" | "]" | "}":
                depth -= 1
            case "," if depth == 0:
                return index
    return None
