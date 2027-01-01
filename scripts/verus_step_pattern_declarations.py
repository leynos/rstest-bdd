"""Declaration and constant comparisons for the step-pattern Verus bridge.

The shipped `PlaceholderScan`, `HintScan`, `Token` and
`PlaceholderOccurrence` declarations must agree with the twins that Verus
compiles under `cfg(verus_keep_ghost)`, and the four brace constants used by
the scan twin must carry the same byte values as the shipped kernel.
"""

import re

from verus_kernel_bridge_declarations import BridgeError, strip_comments
from verus_step_pattern_statements import PairLabels, matching_brace, tokens

PROJECTION_ENUMS = ("Token",)
PROJECTION_STRUCTS = ("PlaceholderOccurrence",)
PROOF_CONSTANTS = ("OPEN_BRACE", "CLOSE_BRACE", "COLON", "BACKSLASH")

_ENUM = re.compile(r"\benum\s+(?P<name>\w+)\s*\{")
_STRUCT = re.compile(r"\bstruct\s+(?P<name>\w+)\s*\{")
_CONST = re.compile(
    r"\bconst\s+(?P<name>[A-Z_]+)\s*:\s*u8\s*=\s*b'(?P<literal>(?:\\'|[^'])*)'\s*;"
)


def parse_enum(text: str, name: str) -> tuple[str, ...]:
    """Return the token sequence of the named enum declaration's body.

    Parameters
    ----------
    text : str
        Kernel source containing an `enum <name> { .. }` declaration.
    name : str
        Enum name to locate.

    Returns
    -------
    tuple[str, ...]
        Lexical tokens of the enum body.

    Raises
    ------
    BridgeError
        If the named enum is absent.
    """
    active = strip_comments(text)
    for match in _ENUM.finditer(active):
        if match.group("name") != name:
            continue
        open_index = match.end() - 1
        close_index = matching_brace(active, open_index)
        return tokens((active[open_index + 1 : close_index],))
    msg = f"missing {name} declaration"
    raise BridgeError(msg)


def parse_struct(text: str, name: str) -> tuple[str, ...]:
    """Return the token sequence of the named struct declaration's body.

    Parameters
    ----------
    text : str
        Kernel source containing a `struct <name> { .. }` declaration.
    name : str
        Struct name to locate.

    Returns
    -------
    tuple[str, ...]
        Lexical tokens of the struct body.

    Raises
    ------
    BridgeError
        If the named struct is absent.
    """
    active = strip_comments(text)
    for match in _STRUCT.finditer(active):
        if match.group("name") != name:
            continue
        open_index = match.end() - 1
        close_index = matching_brace(active, open_index)
        return tokens((active[open_index + 1 : close_index],))
    msg = f"missing {name} declaration"
    raise BridgeError(msg)


def parse_constant(text: str, name: str) -> str:
    """Return the byte literal of a named `const <name>: u8 = b'...';`.

    Parameters
    ----------
    text : str
        Kernel source containing the constant.
    name : str
        Constant name to locate.

    Returns
    -------
    str
        The literal text between the byte quotes.

    Raises
    ------
    BridgeError
        If the named constant is absent or is not a byte literal.
    """
    active = strip_comments(text)
    for match in _CONST.finditer(active):
        if match.group("name") == name:
            return match.group("literal")
    msg = f"missing {name} constant"
    raise BridgeError(msg)


def check_enum_pair(
    shipped: str,
    twin: str,
    name: str,
    labels: PairLabels,
) -> None:
    """Compare one enum's body between the shipped and twin kernel texts.

    Parameters
    ----------
    shipped : str
        Production kernel source.
    twin : str
        Verus-twin kernel source.
    name : str
        Enum name to compare.
    labels : PairLabels
        File labels used in mismatch messages.

    Raises
    ------
    BridgeError
        If the enum is missing from either text or its tokens differ.
    """
    left = parse_enum(shipped, name)
    right = parse_enum(twin, name)
    if left != right:
        msg = f"{labels.shipped}::{name} differs from {labels.twin}::{name}"
        raise BridgeError(msg)


def check_struct_pair(
    shipped: str,
    twin: str,
    name: str,
    labels: PairLabels,
) -> None:
    """Compare one struct's body between the shipped and twin texts.

    Parameters
    ----------
    shipped : str
        Production kernel source.
    twin : str
        Verus-twin kernel source.
    name : str
        Struct name to compare.
    labels : PairLabels
        File labels used in mismatch messages.

    Raises
    ------
    BridgeError
        If the struct is missing from either text or its tokens differ.
    """
    left = parse_struct(shipped, name)
    right = parse_struct(twin, name)
    if left != right:
        msg = f"{labels.shipped}::{name} differs from {labels.twin}::{name}"
        raise BridgeError(msg)


def check_constant_pair(
    shipped: str,
    twin: str,
    name: str,
    labels: PairLabels,
) -> None:
    """Compare one byte constant between the shipped and twin texts.

    Parameters
    ----------
    shipped : str
        Production source.
    twin : str
        Verus-twin source.
    name : str
        Constant name to compare.
    labels : PairLabels
        File labels used in mismatch messages.

    Raises
    ------
    BridgeError
        If the constant is missing from either text or its literal differs.
    """
    left = parse_constant(shipped, name)
    right = parse_constant(twin, name)
    if left != right:
        msg = f"{labels.shipped}::{name} differs from {labels.twin}::{name}"
        raise BridgeError(msg)
