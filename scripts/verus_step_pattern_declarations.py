"""Declaration and constant comparisons for the step-pattern Verus bridge.

The shipped `PlaceholderScan`, `HintScan`, `Token` and
`PlaceholderOccurrence` declarations must agree with the twins that Verus
compiles under `cfg(verus_keep_ghost)`, and the four brace constants used by
the scan twin must carry the same byte values as the shipped kernel.
"""

import dataclasses as dc
import re

from verus_kernel_bridge_declarations import BridgeError, strip_comments
from verus_step_pattern_statements import PairLabels, matching_brace, tokens

PROOF_CONSTANTS = ("OPEN_BRACE", "CLOSE_BRACE", "COLON", "BACKSLASH")
PROJECTION_ENUMS = ("Token",)
PROJECTION_STRUCTS = ("PlaceholderOccurrence",)

_ENUM = re.compile(r"\benum\s+(?P<name>\w+)\s*\{")
_STRUCT = re.compile(r"\bstruct\s+(?P<name>\w+)\s*\{")
_CONST = re.compile(
    r"\bconst\s+(?P<name>[A-Z_]+)\s*:\s*u8\s*=\s*b'(?P<literal>(?:\\'|[^'])*)'\s*;"
)


@dc.dataclass(frozen=True, slots=True)
class DeclarationSpec:
    """Named declarations that must agree between a shipped module and twin."""

    enums: tuple[str, ...] = ()
    structs: tuple[str, ...] = ()
    constants: tuple[str, ...] = ()


def _item_body_tokens(
    text: str, pattern: re.Pattern[str], name: str
) -> tuple[str, ...]:
    """Return the lexical tokens of the named braced item's body."""
    active = strip_comments(text)
    for match in pattern.finditer(active):
        if match.group("name") != name:
            continue
        open_index = match.end() - 1
        close_index = matching_brace(active, open_index)
        return tokens((active[open_index + 1 : close_index],))
    msg = f"missing {name} declaration"
    raise BridgeError(msg)


def _constant_literal(text: str, name: str) -> str:
    """Return the byte literal of the named `const <name>: u8 = b'...';`."""
    active = strip_comments(text)
    for match in _CONST.finditer(active):
        if match.group("name") == name:
            return match.group("literal")
    msg = f"missing {name} constant"
    raise BridgeError(msg)


def _require_equal(
    name: str,
    left: tuple[str, ...] | str,
    right: tuple[str, ...] | str,
    labels: PairLabels,
) -> None:
    """Raise when a shipped/twin item pair differs."""
    if left != right:
        msg = f"{labels.shipped}::{name} differs from {labels.twin}::{name}"
        raise BridgeError(msg)


def _check_bodies(
    texts: tuple[str, str],
    names: tuple[str, ...],
    pattern: re.Pattern[str],
    labels: PairLabels,
) -> None:
    """Compare each named enum or struct body between shipped and twin text."""
    shipped, twin = texts
    for name in names:
        left = _item_body_tokens(shipped, pattern, name)
        right = _item_body_tokens(twin, pattern, name)
        _require_equal(name, left, right, labels)


def _check_constants(
    texts: tuple[str, str],
    names: tuple[str, ...],
    labels: PairLabels,
) -> None:
    """Compare each named byte constant between shipped and twin text."""
    shipped, twin = texts
    for name in names:
        _require_equal(
            name,
            _constant_literal(shipped, name),
            _constant_literal(twin, name),
            labels,
        )


def check_declarations(
    shipped: str,
    twin: str,
    labels: PairLabels,
    spec: DeclarationSpec,
) -> None:
    """Compare the spec's declarations between the shipped and twin texts.

    Parameters
    ----------
    shipped : str
        Production module source.
    twin : str
        Verus-twin module source.
    labels : PairLabels
        File labels used in mismatch messages.
    spec : DeclarationSpec
        Enum, struct and constant names that must agree.
    """
    texts = (shipped, twin)
    _check_bodies(texts, spec.enums, _ENUM, labels)
    _check_bodies(texts, spec.structs, _STRUCT, labels)
    _check_constants(texts, spec.constants, labels)
