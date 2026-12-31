"""Statement-level comparison of the shipped and Verus-twin step-pattern kernel.

The proof root `verus/step_pattern/main.rs` imports the production
`crates/rstest-bdd-patterns/src/pattern/kernel.rs` with `#[path]`. Under
`cfg(verus_keep_ghost)` that file swaps its shipped definitions for a Verus
twin in `kernel/verified.rs` inside `verus! { .. }`. Cargo never compiles both
configurations together, so this module compares the executable statements of
each shipped function with the executable statements of its twin, ignoring
proof-only lines (loop invariants, proof blocks, and assertions). It also
compares the two `PlaceholderScan` and `HintScan` declarations and compares
`placeholder_indices` with both the twin and the production function.
"""

import dataclasses as dc
import re

from verus_kernel_bridge_declarations import BridgeError, strip_comments
from verus_step_pattern_masking import scan_code

PROOF_FUNCTIONS = (
    "is_name_byte",
    "is_ascii_whitespace",
    "scan_name",
    "skip_whitespace",
    "scan_hint",
    "scan_balanced_body",
    "scan_placeholder",
)
PROJECTION_FUNCTION = "placeholder_indices"
PROOF_TYPES = ("PlaceholderScan", "HintScan")

_FUNCTION = re.compile(r"\bfn\s+(?P<name>\w+)\s*\((?P<params>[^)]*)\)")
_ENUM = re.compile(r"\benum\s+(?P<name>\w+)\s*\{")


@dc.dataclass(frozen=True, slots=True)
class PairLabels:
    """File labels used in mismatch diagnostics for a shipped/twin pair."""

    shipped: str
    twin: str


@dc.dataclass(frozen=True, slots=True)
class FunctionBody:
    """One function's parameter list and executable statement lines."""

    params: str
    statements: tuple[str, ...]


def _normalize(line: str) -> str:
    """Collapse runs of whitespace to single spaces."""
    return " ".join(line.split())


_PROOF_ATTRIBUTE_MARKERS = (
    "#[cfg_attr(verus_keep_ghost, verus_spec(",
    "#[verus_spec(",
)


def _attribute_end(text: str, start: int, marker: str) -> int:
    """Return the index just past a proof attribute starting at `start`."""
    depth = 0
    cursor = start + len(marker) - 1
    while cursor < len(text):
        match text[cursor]:
            case "(":
                depth += 1
            case ")":
                depth -= 1
                if depth == 0:
                    cursor += 1
                    break
        cursor += 1
    if cursor < len(text) and text[cursor] == "]":
        cursor += 1
    return cursor


def _proof_attribute_marker(text: str, index: int) -> str | None:
    """Return the proof-attribute marker that starts at `index`, if any."""
    return next(
        (
            marker
            for marker in _PROOF_ATTRIBUTE_MARKERS
            if text.startswith(marker, index)
        ),
        None,
    )


def _strip_proof_attributes(text: str) -> str:
    """Remove `verus_spec` attributes from a kernel text."""
    result: list[str] = []
    index = 0
    while index < len(text):
        marker = _proof_attribute_marker(text, index)
        if marker is not None:
            index = _attribute_end(text, index, marker)
            continue
        result.append(text[index])
        index += 1
    return "".join(result)


def _matching_brace(text: str, open_index: int) -> int:
    """Return the index of the brace matching the one at `open_index`."""
    depth = 0
    for index in range(open_index, len(text)):
        match text[index]:
            case "{":
                depth += 1
            case "}":
                depth -= 1
                if depth == 0:
                    return index
    msg = "unclosed brace while comparing step-pattern kernel statements"
    raise BridgeError(msg)


def _drop_proof_blocks(text: str) -> str:
    """Remove `proof! { ... }` and `proof { ... }` blocks."""
    result: list[str] = []
    index = 0
    while index < len(text):
        match = re.match(r"proof\s*!?\s*\{", text[index:])
        if match is not None:
            end = _matching_brace(text, index + match.end() - 1)
            index = end + 1
            continue
        result.append(text[index])
        index += 1
    return "".join(result)


def _continues_contract(line: str) -> tuple[str | None, bool]:
    """Return the kept line, if any, and whether a contract is still open."""
    stripped = line.strip()
    if stripped != "{":
        return None, True
    indent = line[: len(line) - len(stripped)]
    return indent + "{", False


def _drop_function_contracts(text: str) -> str:
    """Remove `requires`/`ensures`/`decreases` clauses between signature and body."""
    kept: list[str] = []
    in_contract = False
    for line in text.splitlines():
        if in_contract:
            kept_line, in_contract = _continues_contract(line)
            if kept_line is not None:
                kept.append(kept_line)
            continue
        if re.match(r"^(requires|ensures)\b", line.strip()):
            in_contract = True
            continue
        kept.append(line)
    return "\n".join(kept)


_PROOF_LINE = re.compile(
    r"^(assert|assert forall|lemma_|crate::spec::|crate::kernel_lemmas::)"
)
_TOKEN = re.compile(r"\w+|[^\w\s]")


def _is_proof_line(line: str) -> bool:
    """Return whether a normalized line is proof-only."""
    return _PROOF_LINE.match(line) is not None


def _collapses_empty_else(line: str, kept: list[str]) -> bool:
    """Return whether `line` closes an `else` whose body held only proof lines.

    Folding the pair back to the plain `}` keeps an `else` that only carried
    proof blocks equivalent to the shipped `if` with no `else`, while an
    `else` with executable statements stays distinct.

    Returns
    -------
    bool
        Whether `line` was folded into the preceding `} else {` line.
    """
    if line != "}" or not kept:
        return False
    if kept[-1] != "} else {":
        return False
    kept[-1] = "}"
    return True


def _statements(body: str) -> tuple[str, ...]:
    """Split a function body into normalized executable statement lines.

    Executable braces are kept so a statement cannot silently move into or
    out of a block; only proof-only lines are dropped, and an `else` whose
    body held only proof lines is folded back onto its `if`.

    Returns
    -------
    tuple[str, ...]
        The normalized executable lines in source order.
    """
    kept: list[str] = []
    for raw in body.splitlines():
        line = _normalize(raw)
        if not line or line.startswith(("#[", "//")):
            continue
        if _is_proof_line(line):
            continue
        if _collapses_empty_else(line, kept):
            continue
        kept.append(line)
    return tuple(kept)


def _tokens(statements: tuple[str, ...]) -> tuple[str, ...]:
    """Split normalized statement lines into whitespace-free tokens.

    `rustfmt` lays out long struct patterns and match arms differently in the
    shipped and Verus-twin files, so comparing raw lines rejects formatting-only
    changes. Comparing tokens ignores layout while still detecting any changed
    identifier, literal, operator or punctuation mark. A trailing comma before
    a closing delimiter is optional in Rust and is dropped, because `rustfmt`
    adds or removes it depending on whether the item fits on one line.

    Returns
    -------
    tuple[str, ...]
        The normalized lexical tokens with trailing commas removed.
    """
    lexemes = _TOKEN.findall(" ".join(statements))
    return tuple(
        lexeme
        for index, lexeme in enumerate(lexemes)
        if not (
            lexeme == ","
            and index + 1 < len(lexemes)
            and lexemes[index + 1] in {"}", "]", ")"}
        )
    )


def _executable_text(text: str) -> str:
    """Return the text with comments, proof attributes, and proof blocks removed."""
    return _drop_proof_blocks(_strip_proof_attributes(strip_comments(text)))


def parse_functions(text: str) -> dict[str, FunctionBody]:
    """Parse the named functions of one kernel text.

    Parameters
    ----------
    text : str
        Kernel source, with or without Verus proof syntax.

    Returns
    -------
    dict[str, FunctionBody]
        Parameter list and executable statements keyed by function name.
    """
    active = _executable_text(text)
    # Verus contracts sit between a function's signature and its body; drop
    # them before brace matching so they cannot confuse the body search.
    active = _drop_function_contracts(active)
    masked = scan_code(active)
    bodies: dict[str, FunctionBody] = {}
    for match in _FUNCTION.finditer(masked):
        open_index = masked.find("{", match.end())
        if open_index < 0:
            continue
        close_index = _matching_brace(masked, open_index)
        bodies[match.group("name")] = FunctionBody(
            " ".join(match.group("params").split()),
            _statements(active[open_index + 1 : close_index]),
        )
    return bodies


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
        close_index = _matching_brace(active, open_index)
        return _tokens((active[open_index + 1 : close_index],))
    msg = f"missing {name} declaration"
    raise BridgeError(msg)


def check_statement_match(
    shipped: str,
    twin: str,
    labels: PairLabels,
    *,
    names: tuple[str, ...],
) -> None:
    """Compare named functions of the shipped and twin kernel texts.

    Parameters
    ----------
    shipped : str
        Production kernel source.
    twin : str
        Verus-twin kernel source.
    labels : PairLabels
        File labels used in mismatch messages.
    names : tuple[str, ...]
        Function names that must exist and agree.

    An inconsistent pair is reported as `BridgeError` by the helper checks.
    """
    shipped_functions = parse_functions(shipped)
    twin_functions = parse_functions(twin)
    for name in names:
        left = _require_function(shipped_functions, name, labels.shipped)
        right = _require_function(twin_functions, name, labels.twin)
        _assert_functions_agree(name, left, right, labels)


def _require_function(
    functions: dict[str, FunctionBody], name: str, label: str
) -> FunctionBody:
    """Return the named function, raising when the text does not define it."""
    if name not in functions:
        msg = f"{label} does not define {name}"
        raise BridgeError(msg)
    return functions[name]


def _assert_functions_agree(
    name: str, left: FunctionBody, right: FunctionBody, labels: PairLabels
) -> None:
    """Raise when a shipped/twin function pair differs."""
    if left.params != right.params:
        msg = (
            f"{labels.shipped}::{name} parameters differ: "
            f"{left.params!r} vs {right.params!r}"
        )
        raise BridgeError(msg)
    if _tokens(left.statements) != _tokens(right.statements):
        msg = (
            f"{labels.shipped}::{name} executable statements differ from "
            f"{labels.twin}::{name}: {left.statements!r} vs {right.statements!r}"
        )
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
