#!/usr/bin/env python3
"""
Check that the Verus proof verifies the production source-admission kernel.

The proof lane verifies the shipped kernel directly:
`verus/source_admission/main.rs` imports
`crates/rstest-bdd-patterns/src/source/kernel.rs` with `#[path]`, and the
kernel's specifications sit in `cfg(verus_keep_ghost)` attributes that ordinary
builds erase. Two Rust type declarations are therefore selected by
configuration: the Verus-native twin used by the proof, and the shipped
definition. Nothing in Cargo compiles both at once, so this checker closes the
seam mechanically.

It verifies that:

* the proof root's `#[path]` names the production kernel under the repository
  root;
* the kernel declares `checked_add`, `normalized_len`, `first_rejected_len`,
  `admit_feature_len`, `admit_normalized_len`, and `read_transition`, each with
  the exact verified contract attribute attached directly to it;
* the top-level `cfg(verus_keep_ghost)` and `cfg(not(verus_keep_ghost))`
  declarations of `ByteDomain`, `AdmissionExcess`, `ReadEvent`, and
  `ReaderState` agree on their derives, variants, and fields.

Usage
-----
python3 scripts/check_source_admission_bridge.py [--repo-root PATH]

Exit codes
----------
0
    The bridge, contracts, and declaration pairs agree.
1
    A check failed; each failure is reported on standard error.
"""

import re
import sys
import typing as typ
from pathlib import Path

from cyclopts import App, Parameter
from kernel_bridge_source import attached_attributes, comment_free_code, strip_comments
from verus_kernel_bridge_declarations import (
    BridgeError,
    DeclarationSet,
    brace_depths,
    check_declaration_pair,
    parse_declarations,
)

PROOF_ROOT = Path("verus/source_admission/main.rs")
KERNEL_PATH = Path("crates/rstest-bdd-patterns/src/source/kernel.rs")
DECLARATIONS = ("ByteDomain", "AdmissionExcess", "ReadEvent", "ReaderState")


def _contract_pattern(name: str, params: str) -> str:
    """Build the exact verified postcondition regex for one kernel function."""
    return rf"crate::spec::{name}\s*\(\s*{params}\s*,?\s*\)"


# The exact verified postcondition for each kernel function. Matching the
# complete body rejects tautologies and additional clauses that would weaken a
# contract.
EXPECTED_CONTRACTS = {
    "checked_add": _contract_pattern(
        "checked_add_contract", r"a\s+as\s+nat\s*,\s*b\s+as\s+nat\s*,\s*result"
    ),
    "normalized_len": _contract_pattern(
        "normalized_len_contract",
        r"raw_len\s+as\s+nat\s*,\s*ends_with_lf\s*,\s*result",
    ),
    "first_rejected_len": _contract_pattern(
        "first_rejected_contract",
        r"limit\s+as\s+nat\s*,\s*result",
    ),
    "admit_feature_len": _contract_pattern(
        "admit_feature_contract",
        r"raw_len\s+as\s+nat\s*,\s*ends_with_lf\s*,\s*raw_limit\s+as\s+nat"
        r"\s*,\s*max_normalized_len\s*,\s*result",
    ),
    "admit_normalized_len": _contract_pattern(
        "admit_normalized_contract",
        r"raw_len\s+as\s+nat\s*,\s*ends_with_lf\s*,\s*max_normalized_len\s*,"
        r"\s*result",
    ),
    "zero_transition": _contract_pattern(
        "zero_transition_contract",
        r"raw_len\s+as\s+nat\s*,\s*raw_limit\s+as\s+nat\s*,\s*result",
    ),
    "positive_transition": _contract_pattern(
        "positive_transition_contract",
        r"raw_len\s+as\s+nat\s*,\s*count\s+as\s+nat\s*,\s*raw_limit\s+as\s+nat"
        r"\s*,\s*result",
    ),
    "read_transition": _contract_pattern(
        "read_transition_contract",
        r"raw_len\s+as\s+nat\s*,\s*event\s*,\s*raw_limit\s+as\s+nat\s*,"
        r"\s*result",
    ),
}

# A `cfg_attr(verus_keep_ghost, verus_spec(..))` attribute. The greedy body
# accepts nested parentheses such as `admit_feature_contract(..)`.
_CONTRACT_ATTRIBUTE = re.compile(
    r"#\[\s*cfg_attr\s*\(\s*verus_keep_ghost\s*,\s*"
    r"verus_spec\s*\((?P<body>.*)\)\s*\)\s*\]",
    flags=re.DOTALL,
)


def _require_proof_root(proof_root: Path) -> None:
    """Raise when the proof root file is absent."""
    _require_file(proof_root, f"proof root does not exist: {PROOF_ROOT}")


def _require_file(path: Path, message: str) -> None:
    """Raise `BridgeError(message)` unless `path` is a regular file."""
    if not path.is_file():
        raise BridgeError(message)


def _require_single(
    matches: list[re.Match[str]],
    missing: str,
    duplicate: str,
) -> re.Match[str]:
    """Return the single match, raising the named error for none or several."""
    if not matches:
        raise BridgeError(missing)
    if len(matches) > 1:
        raise BridgeError(duplicate)
    return matches[0]


def _first_declaration_path_attribute(attributes: list[str]) -> str | None:
    """Return the path from the first attached `#[path = ".."]`, if any."""
    for attribute in attributes:
        candidate = re.fullmatch(r'#\[\s*path\s*=\s*"([^"]+)"\s*\]', attribute)
        if candidate is not None:
            return candidate.group(1)
    return None


def _kernel_declaration_path(
    structural: str, active: str, declaration: re.Match[str], depths: list[int]
) -> str | None:
    """Return the `#[path]` of the proof root's kernel module declaration."""
    attributes = attached_attributes(
        structural[: declaration.start()], active[: declaration.start()]
    )
    if any(
        re.match(r"#\[\s*cfg(?:_attr)?\s*\(", attribute) for attribute in attributes
    ):
        msg = (
            f"{PROOF_ROOT} imports kernel conditionally; the proof build "
            "import must be unconditional"
        )
        raise BridgeError(msg)
    if depths[declaration.start()] != 0:
        msg = f"{PROOF_ROOT} imports kernel inside a nested scope"
        raise BridgeError(msg)
    return _first_declaration_path_attribute(attributes)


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
        Raised when the proof root is missing, does not declare exactly one
        top-level unconditional `kernel` module with a `#[path]` attribute, or
        that path is absent.
    """
    proof_root = root / PROOF_ROOT
    _require_proof_root(proof_root)
    text = proof_root.read_text(encoding="utf-8")
    structural = comment_free_code(text)
    active = strip_comments(text)
    matcher = re.finditer(r"\bmod\s+kernel\s*;", structural)
    declaration = _require_single(
        list(matcher),
        f"{PROOF_ROOT} does not import a module named kernel by #[path]",
        f"{PROOF_ROOT} has multiple kernel module declarations",
    )
    depths = brace_depths(structural)
    declared_path = _kernel_declaration_path(structural, active, declaration, depths)
    if declared_path is None:
        msg = f"{PROOF_ROOT} does not import a module named kernel by #[path]"
        raise BridgeError(msg)
    return (proof_root.parent / declared_path).resolve()


def _require_imported_kernel(root: Path) -> Path:
    """Return the kernel file the proof root imports, after checking it."""
    imported = proof_module_path(root)
    expected = (root / KERNEL_PATH).resolve()
    if imported != expected:
        msg = f"proof root imports {imported}, expected {expected}"
        raise BridgeError(msg)
    _require_file(imported, f"imported kernel file does not exist: {imported}")
    return imported


def _contract_attributes(structural: str, active: str, function: str) -> list[str]:
    """Return attributes attached directly to the one `function` definition."""
    matcher = re.finditer(rf"\bpub\s+fn\s+{re.escape(function)}\b", structural)
    definition = _require_single(
        list(matcher),
        f"{KERNEL_PATH} does not declare {function}",
        f"{KERNEL_PATH} defines {function} more than once",
    )
    return attached_attributes(
        structural[: definition.start()], active[: definition.start()]
    )


def _is_conditional_attribute(attribute: str) -> bool:
    """Return whether `attribute` gates the item on configuration."""
    return re.match(r"#\[\s*cfg(?:_attr)?\s*\(", attribute) is not None and not (
        _CONTRACT_ATTRIBUTE.fullmatch(attribute) is not None
    )


def _is_expected_contract(attribute: str, function: str) -> bool:
    """Return whether `attribute` attaches the exact verified postcondition."""
    match = _CONTRACT_ATTRIBUTE.fullmatch(attribute)
    if match is None:
        return False
    body = match.group("body").strip()
    prefix = re.match(r"result\s*=>\s*ensures\s+", body)
    if prefix is None:
        return False
    clause = body[prefix.end() :].strip().rstrip(",")
    return (
        re.fullmatch(EXPECTED_CONTRACTS[function], clause.strip(), flags=re.DOTALL)
        is not None
    )


def _require_function_contract(structural: str, active: str, function: str) -> None:
    """Require the exact verified contract on an unconditional definition."""
    attributes = _contract_attributes(structural, active, function)
    if not any(_is_expected_contract(attribute, function) for attribute in attributes):
        msg = (
            f"{KERNEL_PATH} does not attach the verified kernel contract "
            f"(verus_spec) to {function}"
        )
        raise BridgeError(msg)
    if any(_is_conditional_attribute(attribute) for attribute in attributes):
        msg = (
            f"{KERNEL_PATH} conditionally compiles {function}; the proof "
            "contract must attach to the unconditional definition"
        )
        raise BridgeError(msg)


def check_bridge(root: Path) -> None:
    """
    Run every bridge, contract, and declaration check.

    The individual checks report a `BridgeError` through the helpers they
    call.

    Parameters
    ----------
    root : Path
        Repository root.
    """
    imported = _require_imported_kernel(root)
    text = imported.read_text(encoding="utf-8")
    structural = comment_free_code(text)
    active = strip_comments(text)
    for function in EXPECTED_CONTRACTS:
        _require_function_contract(structural, active, function)
    declarations: DeclarationSet = parse_declarations(text)
    for name in DECLARATIONS:
        check_declaration_pair(declarations, name)


#: The command-line application, following the scripting standards' Cyclopts
#: convention; the repository root is settable from `RSTEST_BDD_REPO_ROOT`.
app = App(name="check-source-admission-bridge", help=__doc__)


@app.default
def main(
    *,
    repo_root: typ.Annotated[
        Path | None, Parameter(env_var="RSTEST_BDD_REPO_ROOT")
    ] = None,
) -> None:
    """
    Check the proof-to-production bridge for the source-admission kernel.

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
        print(f"source-admission-bridge: {error}", file=sys.stderr)
        raise SystemExit(1) from error


if __name__ == "__main__":
    app()
