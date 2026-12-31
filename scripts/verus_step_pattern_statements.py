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


def _strip_proof_attributes(text: str) -> str:
    """Remove `verus_spec` attributes from a kernel text."""
    result: list[str] = []
    index = 0
    markers = (
        "#[cfg_attr(verus_keep_ghost, verus_spec(",
        "#[verus_spec(",
    )
    while index < len(text):
        matched = next(
            (marker for marker in markers if text.startswith(marker, index)), None
        )
        if matched is not None:
            depth = 0
            cursor = index + len(matched) - 1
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
            index = cursor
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


def _drop_function_contracts(text: str) -> str:
    """Remove `requires`/`ensures`/`decreases` clauses between signature and body."""
    lines = text.splitlines()
    kept: list[str] = []
    in_contract = False
    for line in lines:
        stripped = line.strip()
        if re.match(r"^(requires|ensures)\b", stripped):
            in_contract = True
        if in_contract:
            if stripped == "{":
                kept.append(line[: len(line) - len(stripped)] + "{")
                in_contract = False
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


def _is_empty_else_close(line: str, kept: list[str]) -> bool:
    """Return whether `line` closes an `else` whose body held only proof lines."""
    return line == "}" and bool(kept) and kept[-1] == "} else {"


def _statements(body: str) -> tuple[str, ...]:
    """Split a function body into normalized executable statement lines."""
    kept: list[str] = []
    for raw in body.splitlines():
        line = _normalize(raw)
        if not line or line.startswith(("#[", "//")):
            continue
        if _is_proof_line(line):
            continue
        if _is_empty_else_close(line, kept):
            kept.pop()
            continue
        if line in {"{", "}"}:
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
    """Parse the named functions of one kernel text."""
    active = _executable_text(text)
    # Verus contracts sit between a function's signature and its body; drop
    # them before brace matching so they cannot confuse the body search.
    active = _drop_function_contracts(active)
    bodies: dict[str, FunctionBody] = {}
    for match in _FUNCTION.finditer(active):
        open_index = active.find("{", match.end())
        if open_index < 0:
            continue
        close_index = _matching_brace(active, open_index)
        bodies[match.group("name")] = FunctionBody(
            " ".join(match.group("params").split()),
            _statements(active[open_index + 1 : close_index]),
        )
    return bodies


def parse_enum(text: str, name: str) -> tuple[str, ...]:
    """Return the token sequence of the named enum declaration's body."""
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
    """Compare named functions of the shipped and twin kernel texts."""
    shipped_functions = parse_functions(shipped)
    twin_functions = parse_functions(twin)
    for name in names:
        if name not in shipped_functions:
            msg = f"{labels.shipped} does not define {name}"
            raise BridgeError(msg)
        if name not in twin_functions:
            msg = f"{labels.twin} does not define {name}"
            raise BridgeError(msg)
        left = shipped_functions[name]
        right = twin_functions[name]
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
    """Compare one enum's body between the shipped and twin kernel texts."""
    left = parse_enum(shipped, name)
    right = parse_enum(twin, name)
    if left != right:
        msg = f"{labels.shipped}::{name} differs from {labels.twin}::{name}"
        raise BridgeError(msg)
