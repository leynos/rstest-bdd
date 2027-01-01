#!/usr/bin/env python3
"""
Check that the Verus proof verifies the production step-pattern kernel.

The proof lane verifies the shipped kernel directly: `verus/step_pattern/main.rs`
imports `crates/rstest-bdd-patterns/src/pattern/kernel.rs` with `#[path]`, and
that file swaps its shipped definitions for a Verus twin in
`kernel/verified.rs` when `cfg(verus_keep_ghost)` is set. Nothing in Cargo
compiles both configurations at once, so this checker closes the seam
mechanically.

It verifies that:

* the proof root's `#[path]` names the production kernel under the repository
  root;
* the kernel re-exports the verified twin's `scan_name`, `skip_whitespace`,
  `scan_placeholder`, `project_occurrences`, `Token`, `PlaceholderOccurrence`,
  `PlaceholderScan`, and `HintScan`
  under `cfg(verus_keep_ghost)`;
* the shipped declarations and executable statements of the scan functions and
  the projection function match the twin's statement for statement;
* the `PlaceholderScan`, `HintScan`, `Token`, and `PlaceholderOccurrence`
  declarations agree between the two configurations; and
* the brace constants agree between the shipped kernel and the scan twin.

Usage
-----
python3 scripts/check_verus_step_pattern_bridge.py [--repo-root PATH]

Exit codes
----------
0
    The bridge, exports, declarations, and statements agree.
1
    A check failed; each failure is reported on standard error.
"""

import re
import sys
import typing as typ
from pathlib import Path

from cyclopts import App, Parameter
from verus_kernel_bridge_declarations import BridgeError, strip_comments
from verus_step_pattern_declarations import (
    PROJECTION_ENUMS,
    PROJECTION_STRUCTS,
    PROOF_CONSTANTS,
    check_constant_pair,
    check_enum_pair,
    check_struct_pair,
)
from verus_step_pattern_masking import scan_code
from verus_step_pattern_statements import (
    PROJECTION_FUNCTIONS,
    PROOF_FUNCTIONS,
    PROOF_TYPES,
    PairLabels,
    check_statement_match,
)

PROOF_ROOT = Path("verus/step_pattern/main.rs")
KERNEL_PATH = Path("crates/rstest-bdd-patterns/src/pattern/kernel.rs")
PROJECTION_PATH = Path("crates/rstest-bdd-patterns/src/pattern/kernel/projection.rs")
TWIN_PATH = Path("crates/rstest-bdd-patterns/src/pattern/kernel/verified.rs")
PROJECTION_TWIN_PATH = Path(
    "crates/rstest-bdd-patterns/src/pattern/kernel/verified_projection.rs"
)

_REQUIRED_EXPORTS = (
    "HintScan",
    "PlaceholderOccurrence",
    "PlaceholderScan",
    "Token",
    "project_occurrences",
    "scan_name",
    "scan_placeholder",
    "skip_whitespace",
)


def _require_proof_root(proof_root: Path) -> None:
    """Raise when the proof root file is absent."""
    if not proof_root.is_file():
        msg = f"proof root does not exist: {PROOF_ROOT}"
        raise BridgeError(msg)


def _trailing_space_start(active: str, cursor: int) -> int:
    """Return the index just past the last non-space character before `cursor`."""
    while cursor > 0 and active[cursor - 1].isspace():
        cursor -= 1
    return cursor


def _attribute_opening(active: str, end: int) -> int:
    """Return the index of the `#` opening the `#[...]` group closed at `end`.

    Returns
    -------
    int
        The index of the opening `#`, or `-1` when no complete bracket group
        ends at `end`.
    """
    depth = 0
    index = end
    while index >= 0:
        match active[index]:
            case "]":
                depth += 1
            case "[":
                depth -= 1
                if depth == 0:
                    break
        index -= 1
    if index <= 0 or active[index - 1] != "#":
        return -1
    return index - 1


def _attached_attributes(active: str, start: int) -> list[str]:
    """Return the outer attributes attached to the item at `start`.

    Characters before `start` are walked backwards over whitespace and
    complete `#[...]` attribute groups only, so an earlier declaration's
    attribute or a path-looking string in another item is never read as this
    item's attribute.

    Returns
    -------
    list[str]
        The attribute groups in source order, each including `#[` and `]`.
    """
    attributes: list[str] = []
    masked = scan_code(active)
    cursor = start
    while True:
        cursor = _trailing_space_start(active, cursor)
        if cursor <= 1 or active[cursor - 1] != "]":
            break
        opening = _attribute_opening(masked, cursor - 1)
        if opening < 0:
            break
        attributes.append(active[opening:cursor])
        cursor = opening
    attributes.reverse()
    return attributes


def _kernel_module_match(active: str) -> re.Match[str]:
    """Return the proof root's single top-level `mod kernel;` match."""
    matches = list(re.finditer(r"\bmod\s+kernel\s*;", active))
    if len(matches) != 1:
        msg = f"{PROOF_ROOT} must import a module named kernel once by #[path]"
        raise BridgeError(msg)
    match = matches[0]
    prefix = active[: match.start()]
    if prefix.count("{") != prefix.count("}"):
        msg = f"{PROOF_ROOT} imports kernel inside a nested scope"
        raise BridgeError(msg)
    return match


def _kernel_path_attribute(attached: list[str]) -> str:
    """Return the proof root's `#[path]` attribute, rejecting a conditional one."""
    if any(re.match(r"#\[\s*cfg(?:_attr)?\s*\(", attr) for attr in attached):
        msg = (
            f"{PROOF_ROOT} imports kernel conditionally; "
            "the proof build import must be unconditional"
        )
        raise BridgeError(msg)
    paths = [
        m.group(1)
        for attr in attached
        if (m := re.match(r'#\[\s*path\s*=\s*"([^"]+)"\s*\]', attr))
    ]
    if not paths:
        msg = f"{PROOF_ROOT} does not import a module named kernel by #[path]"
        raise BridgeError(msg)
    return paths[-1]


def _single_kernel_declaration(active: str) -> str:
    """Return the `#[path]` of the proof root's single kernel import."""
    match = _kernel_module_match(active)
    attached = _attached_attributes(active, match.start())
    return _kernel_path_attribute(attached)


def _kernel_path(root: Path) -> Path:
    """Return the production kernel path the proof root imports."""
    proof_root = root / PROOF_ROOT
    _require_proof_root(proof_root)
    active = strip_comments(proof_root.read_text(encoding="utf-8"))
    declared = _single_kernel_declaration(active)
    imported = (proof_root.parent / declared).resolve()
    expected = (root / KERNEL_PATH).resolve()
    if imported != expected:
        msg = f"proof root imports {imported}, expected {expected}"
        raise BridgeError(msg)
    if not imported.is_file():
        msg = f"imported kernel file does not exist: {imported}"
        raise BridgeError(msg)
    return imported


def _reexported_twin_names(active: str) -> set[str]:
    """Return every name the kernel re-exports from `verified`."""
    exports = re.findall(
        r"pub\s+use\s+verified::\s*\{([^}]*)\}", active, flags=re.DOTALL
    )
    return {
        name.strip() for group in exports for name in group.split(",") if name.strip()
    }


def _require_gated_module(
    active: str, module: str, path: str, description: str
) -> None:
    """Raise unless `active` declares `module` gated on `verus_keep_ghost`."""
    pattern = (
        r"#\[cfg\(verus_keep_ghost\)\]\s*#\[path\s*=\s*"
        + re.escape(f'"{path}"')
        + r"\]\s*mod\s+"
        + module
        + r"\s*;"
    )
    if not re.search(pattern, active):
        msg = f"{KERNEL_PATH} does not declare the gated {description}"
        raise BridgeError(msg)


def _require_twin_exports(active: str) -> None:
    """Check that the kernel re-exports every twin function and type."""
    names = _reexported_twin_names(active)
    missing = [name for name in _REQUIRED_EXPORTS if name not in names]
    if missing:
        msg = (
            f"{KERNEL_PATH} does not re-export verified items under "
            f"cfg(verus_keep_ghost): {missing}"
        )
        raise BridgeError(msg)
    _require_gated_module(
        active, "verified", "kernel/verified.rs", "verified twin module"
    )
    _require_gated_module(
        active,
        "verified_projection",
        "kernel/verified_projection.rs",
        "verified projection module",
    )


def _require_file(root: Path, relative: Path, description: str) -> Path:
    """Return `root / relative`, raising when that file does not exist."""
    path = root / relative
    if not path.is_file():
        msg = f"{description} does not exist: {relative}"
        raise BridgeError(msg)
    return path


def _read_pair(
    shipped: Path, shipped_label: str, twin: Path, twin_label: str
) -> tuple[str, str, PairLabels]:
    """Read a shipped module and its twin, labelling both for diagnostics."""
    labels = PairLabels(shipped=shipped_label, twin=twin_label)
    return (
        shipped.read_text(encoding="utf-8"),
        twin.read_text(encoding="utf-8"),
        labels,
    )


def check_bridge(root: Path) -> None:
    """
    Run every step-pattern bridge check.

    Parameters
    ----------
    root : Path
        Repository root.
    """
    kernel_text, twin_text, labels = _read_pair(
        _kernel_path(root),
        str(KERNEL_PATH),
        _require_file(root, TWIN_PATH, "verified twin"),
        str(TWIN_PATH),
    )
    _require_twin_exports(strip_comments(kernel_text))
    check_statement_match(kernel_text, twin_text, labels, names=PROOF_FUNCTIONS)
    projection_text, projection_twin_text, projection_labels = _read_pair(
        _require_file(root, PROJECTION_PATH, "production projection module"),
        str(PROJECTION_PATH),
        _require_file(root, PROJECTION_TWIN_PATH, "verified projection twin"),
        str(PROJECTION_TWIN_PATH),
    )
    check_statement_match(
        projection_text,
        projection_twin_text,
        projection_labels,
        names=PROJECTION_FUNCTIONS,
    )
    for name in PROOF_TYPES:
        check_enum_pair(kernel_text, twin_text, name, labels)
    for name in PROJECTION_ENUMS:
        check_enum_pair(kernel_text, projection_twin_text, name, projection_labels)
    for name in PROJECTION_STRUCTS:
        check_struct_pair(kernel_text, projection_twin_text, name, projection_labels)
    for name in PROOF_CONSTANTS:
        check_constant_pair(kernel_text, twin_text, name, labels)


#: The command-line application, following the scripting standards' Cyclopts
#: convention; the repository root is settable from `RSTEST_BDD_REPO_ROOT`.
app = App(name="check-verus-step-pattern-bridge", help=__doc__)


@app.default
def main(
    *,
    repo_root: typ.Annotated[
        Path | None, Parameter(env_var="RSTEST_BDD_REPO_ROOT")
    ] = None,
) -> None:
    """
    Check the proof-to-production bridge.

    Parameters
    ----------
    repo_root : Path | None
        Repository root to check, defaulting to the current directory.

    Raises
    ------
    SystemExit
        Raised with status 1 when a check fails.
    """
    root = Path.cwd() if repo_root is None else repo_root
    try:
        check_bridge(root.resolve())
    except BridgeError as error:
        print(f"verus-step-pattern-bridge: {error}", file=sys.stderr)
        raise SystemExit(1) from error


if __name__ == "__main__":
    app()
