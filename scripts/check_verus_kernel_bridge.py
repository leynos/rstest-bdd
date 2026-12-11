#!/usr/bin/env python3
"""
Check that the Verus proof verifies the production borrow-compatibility kernel.

The proof lane verifies the shipped kernel directly: `verus/harness_borrow/main.rs`
imports the production file with `#[path]`, and the kernel's specifications sit
in `cfg(verus_keep_ghost)` attributes that ordinary builds erase. Two Rust type
declarations are therefore selected by configuration: the Verus-native twin
used by the proof, and the shipped definition. Nothing in Cargo compiles both
at once, so this checker closes the seam mechanically.

It verifies that:

* the proof root's `#[path]` names the production kernel under the repository
  root;
* the kernel declares `first_harness_conflict` and carries the verified
  contract attribute;
* the `cfg(verus_keep_ghost)` and `cfg(not(verus_keep_ghost))` declarations of
  `HarnessAccess` and `BorrowConflict` agree on their derives, variants, and
  fields.

Usage
-----
python3 scripts/check_verus_kernel_bridge.py [--repo-root PATH]

Exit codes
----------
0
    The bridge and both declaration pairs agree.
1
    A check failed; each failure is reported on standard error.
"""

import argparse
import dataclasses as dc
import re
import sys
from pathlib import Path

PROOF_ROOT = Path("verus/harness_borrow/main.rs")
KERNEL_PATH = Path(
    "crates/rstest-bdd-macros/src/codegen/wrapper/args/harness_borrow/kernel.rs"
)
GATED = "cfg(verus_keep_ghost)"
SHIPPED = "cfg(not(verus_keep_ghost))"


class BridgeError(Exception):
    """A single bridge or declaration mismatch."""


@dc.dataclass(frozen=True, slots=True)
class Declaration:
    """One parsed type declaration: its derives, body, and kind."""

    kind: str
    name: str
    derives: tuple[str, ...]
    body: str


def proof_module_path(root: Path) -> Path:
    """
    Return the kernel file named by the proof root's `#[path]`.

    Parameters
    ----------
    root : Path
        Repository root.

    Returns
    -------
    Path
        Absolute path of the imported kernel file.

    Raises
    ------
    BridgeError
        Raised when the proof root or its `mod kernel` declaration is missing.
    """
    proof_root = root / PROOF_ROOT
    if not proof_root.is_file():
        msg = f"proof root does not exist: {PROOF_ROOT}"
        raise BridgeError(msg)
    text = proof_root.read_text(encoding="utf-8")
    pattern = re.compile(r'#\[path\s*=\s*"([^"]+)"\]\s*\n\s*mod\s+kernel\s*;')
    match = pattern.search(text)
    if match is None:
        msg = f"{PROOF_ROOT} does not import a module named kernel by #[path]"
        raise BridgeError(msg)
    return (proof_root.parent / match.group(1)).resolve()


def _gated_block(text: str) -> str:
    """Return the body of the kernel's `verus! { .. }` block."""
    start = text.find("verus! {")
    if start < 0:
        msg = "kernel file has no verus! block"
        raise BridgeError(msg)
    depth = 0
    for index in range(start, len(text)):
        match text[index]:
            case "{":
                depth += 1
            case "}":
                depth -= 1
                if depth == 0:
                    return text[start + len("verus! {") : index]
    msg = "kernel file's verus! block is not closed"
    raise BridgeError(msg)


def _items(text: str, *, gated: bool) -> list[Declaration]:
    """Parse enum and struct declarations from one configuration branch."""
    if gated:
        target = _gated_block(text)
        pattern = re.compile(
            r"(?P<derives>(?:#\[derive\([^)]*\)\]\s*)*)"
            r"pub\s+(?P<kind>enum|struct)\s+(?P<name>\w+)\s*\{(?P<body>[^}]*)\}",
            flags=re.DOTALL,
        )
        matches = list(pattern.finditer(target))
    else:
        pattern = re.compile(
            r"#\[cfg\(not\(verus_keep_ghost\)\)\]\s*"
            r"(?P<derives>(?:#\[derive\([^)]*\)\]\s*)*)"
            r"pub\s+(?P<kind>enum|struct)\s+(?P<name>\w+)\s*\{(?P<body>[^}]*)\}",
            flags=re.DOTALL,
        )
        matches = list(pattern.finditer(text))
    declarations = []
    for match in matches:
        derives = tuple(
            sorted(
                part.strip()
                for group in re.findall(
                    r"#\[derive\(([^)]*)\)\]", match.group("derives")
                )
                for part in group.split(",")
            )
        )
        body = " ".join(match.group("body").split())
        declarations.append(
            Declaration(match.group("kind"), match.group("name"), derives, body)
        )
    return declarations


def parse_declarations(text: str) -> list[Declaration]:
    """
    Parse the type declarations selected by each configuration branch.

    Parameters
    ----------
    text : str
        Contents of the kernel file.

    Returns
    -------
    list[Declaration]
        The gated declarations followed by the shipped declarations.
    """
    return _items(text, gated=True) + _items(text, gated=False)


def _declaration(declarations: list[Declaration], start: int, name: str) -> Declaration:
    """Return the named declaration in one half of the parsed list."""
    for declaration in declarations[start:]:
        if declaration.name == name:
            return declaration
    msg = f"missing {name} declaration"
    raise BridgeError(msg)


def check_declaration_pair(declarations: list[Declaration], name: str) -> None:
    """
    Compare the gated and shipped declarations of one type.

    Parameters
    ----------
    declarations : list[Declaration]
        Parsed declarations from the kernel file.
    name : str
        Type name to compare.

    Raises
    ------
    BridgeError
        Raised when the two branches disagree.
    """
    half = len(declarations) // 2
    gated = _declaration(declarations[:half], 0, name)
    shipped = _declaration(declarations[half:], 0, name)
    gated_body = gated.body
    shipped_body = shipped.body
    if (gated.kind, gated.derives, gated_body) != (
        shipped.kind,
        shipped.derives,
        shipped_body,
    ):
        msg = (
            f"{name} declarations disagree between {GATED} and {SHIPPED}\n"
            f"  gated:   {gated.kind} derives={gated.derives} body={gated_body}\n"
            f"  shipped: {shipped.kind} derives={shipped.derives} body={shipped_body}"
        )
        raise BridgeError(msg)


def _require_imported_kernel(root: Path) -> Path:
    """
    Return the kernel file the proof root imports, after checking it.

    Parameters
    ----------
    root : Path
        Repository root.

    Returns
    -------
    Path
        The imported kernel file.

    Raises
    ------
    BridgeError
        Raised when the proof root imports another file or it is missing.
    """
    imported = proof_module_path(root)
    expected = (root / KERNEL_PATH).resolve()
    if imported != expected:
        msg = f"proof root imports {imported}, expected {expected}"
        raise BridgeError(msg)
    if not imported.is_file():
        msg = f"imported kernel file does not exist: {imported}"
        raise BridgeError(msg)
    return imported


def _require_kernel_contract(text: str) -> None:
    """
    Check that the imported file declares the kernel and its contract.

    Parameters
    ----------
    text : str
        The imported kernel file's text.

    Raises
    ------
    BridgeError
        Raised when the function or the contract is absent.
    """
    if not re.search(r"\bfn\s+first_harness_conflict\b", text):
        msg = f"{KERNEL_PATH} does not declare first_harness_conflict"
        raise BridgeError(msg)
    if "kernel_contract" not in text:
        msg = f"{KERNEL_PATH} does not carry the verified kernel contract"
        raise BridgeError(msg)


def check_bridge(root: Path) -> None:
    """
    Run every bridge and declaration check.

    The individual checks report a `BridgeError` through the helpers they
    call.

    Parameters
    ----------
    root : Path
        Repository root.
    """
    imported = _require_imported_kernel(root)
    text = imported.read_text(encoding="utf-8")
    _require_kernel_contract(text)
    declarations = parse_declarations(text)
    for name in ("HarnessAccess", "BorrowConflict"):
        check_declaration_pair(declarations, name)


def main(argv: list[str] | None = None) -> int:
    """
    Run the bridge check as a command.

    Parameters
    ----------
    argv : list[str] | None
        Command-line arguments, defaulting to ``sys.argv[1:]``.

    Returns
    -------
    int
        Process exit status: 0 on success, 1 on a failed check.
    """
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--repo-root",
        type=Path,
        default=Path.cwd(),
        help="Repository root to check (default: current directory)",
    )
    args = parser.parse_args(argv)
    try:
        check_bridge(args.repo_root.resolve())
    except BridgeError as error:
        print(f"verus-kernel-bridge: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
