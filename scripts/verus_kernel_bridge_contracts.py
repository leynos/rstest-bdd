"""Check the verified contract attributes attached to the production kernels.

`verus/harness_borrow/main.rs` imports the borrow-compatibility kernel, whose
`first_harness_conflict` must carry the exact verified postcondition, and
`verus/scenario_fold/main.rs` imports the scenario-fold kernel, whose four
functions must each carry their verified contract. The two checks share the
same attribute-shape rules: a contract is a
`cfg_attr(verus_keep_ghost, verus_spec(..))` attached directly to the
definition, and a gate or an intervening item does not count as evidence.

The proof-root paths and the kernel contract map live here so the bridge
checker and this module agree: the checker imports them and the tests match
errors against them.
"""

import re
from pathlib import Path

from verus_kernel_bridge_declarations import (
    BridgeError,
    attached_attributes,
    strip_comments,
)

#: The borrow-compatibility proof root.
PROOF_ROOT = Path("verus/harness_borrow/main.rs")
#: The borrow-compatibility production kernel the proof root must import.
KERNEL_PATH = Path(
    "crates/rstest-bdd-macros/src/codegen/wrapper/args/harness_borrow/kernel.rs"
)

#: The scenario-fold proof root.
FOLD_PROOF_ROOT = Path("verus/scenario_fold/main.rs")
#: The scenario-fold production kernel the proof root must import.
FOLD_KERNEL_PATH = Path("crates/rstest-bdd/src/runner/engine/fold_kernel.rs")
#: Each fold kernel function and the spec it must carry.
FOLD_CONTRACTS: dict[str, str] = {
    "terminal_of": "terminal_contract",
    "first_terminal_index": "first_terminal_contract",
    "resolve_skip_policy": "policy_contract",
    "fold_harness_result": "fold_contract",
}

# A `cfg_attr(verus_keep_ghost, verus_spec(..))` attribute. The greedy body
# accepts nested parentheses such as `kernel_contract(..)`.
_CONTRACT_ATTRIBUTE = re.compile(
    r"#\[\s*cfg_attr\s*\(\s*verus_keep_ghost\s*,\s*"
    r"verus_spec\s*\((?P<body>.*)\)\s*\)\s*\]",
    flags=re.DOTALL,
)

# The exact verified postcondition. Matching the complete body rejects
# tautologies and additional clauses that would weaken the kernel contract.
_EXPECTED_CONTRACT_BODY = re.compile(
    r"\s*result\s*=>\s*ensures\s+crate::spec::kernel_contract\s*\(\s*"
    r"requests@\s*,\s*result\s*\)\s*,?\s*"
)


def _expected_fold_body(contract: str, args_pattern: str) -> re.Pattern[str]:
    """Return the exact verified postcondition body for one fold kernel call."""
    return re.compile(
        r"\s*result\s*=>\s*ensures\s+crate::spec::"
        + re.escape(contract)
        + r"\s*\(\s*"
        + args_pattern
        + r"\s*,?\s*\)\s*,?\s*"
    )


# The exact verified postcondition for each fold kernel function. Matching the
# complete body rejects tautologies and additional clauses that would weaken
# the kernel contract, and pins the argument shape the proof root verifies.
_FOLD_CONTRACT_BODIES: dict[str, re.Pattern[str]] = {
    "terminal_of": _expected_fold_body("terminal_contract", r"status\s*,\s*result"),
    "first_terminal_index": _expected_fold_body(
        "first_terminal_contract",
        r"statuses@\s*,\s*match\s+result\s*\{\s*"
        r"Some\s*\(\s*k\s*\)\s*=>\s*Some\s*\(\s*k\s+as\s+int\s*\)"
        r"\s*,\s*None\s*=>\s*None\s*,?\s*\}\s*,?",
    ),
    "resolve_skip_policy": _expected_fold_body(
        "policy_contract",
        r"plan_allows_skipping\s*,\s*fail_on_skipped\s*,\s*result",
    ),
    "fold_harness_result": _expected_fold_body(
        "fold_contract",
        r"explicit_failure\s*,\s*step_count\s*,\s*forced\s*,\s*result",
    ),
}


def _is_contract_attribute(attribute: str) -> bool:
    """Return whether `attribute` applies the exact verified postcondition."""
    match = _CONTRACT_ATTRIBUTE.fullmatch(attribute)
    return (
        match is not None
        and _EXPECTED_CONTRACT_BODY.fullmatch(match.group("body")) is not None
    )


def _is_conditional_attribute(attribute: str) -> bool:
    """Return whether `attribute` gates the item on configuration."""
    return re.match(
        r"#\[\s*cfg(?:_attr)?\s*\(", attribute
    ) is not None and not _is_contract_attribute(attribute)


def _first_harness_conflict_attributes(active: str) -> list[str]:
    """
    Return the attributes attached to the one `first_harness_conflict` definition.

    Parameters
    ----------
    active : str
        Comment-free kernel text.

    Returns
    -------
    list[str]
        Attribute blocks attached directly to the definition.

    Raises
    ------
    BridgeError
        Raised when the function is absent or defined more than once.
    """
    matches = list(re.finditer(r"\bpub\s+fn\s+first_harness_conflict\b", active))
    if not matches:
        msg = f"{KERNEL_PATH} does not declare first_harness_conflict"
        raise BridgeError(msg)
    if len(matches) > 1:
        msg = f"{KERNEL_PATH} defines first_harness_conflict more than once"
        raise BridgeError(msg)
    return attached_attributes(active[: matches[0].start()])


def _require_contract_attributes(attributes: list[str]) -> None:
    """
    Check that `first_harness_conflict` carries its contract unconditionally.

    Parameters
    ----------
    attributes : list[str]
        Attribute blocks attached directly to the definition.

    Raises
    ------
    BridgeError
        Raised when the verified contract is absent or the definition is
        conditionally compiled.
    """
    has_contract = any(_is_contract_attribute(attribute) for attribute in attributes)
    if not has_contract:
        msg = (
            f"{KERNEL_PATH} does not attach the verified kernel contract "
            "(verus_spec) to first_harness_conflict"
        )
        raise BridgeError(msg)
    is_conditional = any(
        _is_conditional_attribute(attribute) for attribute in attributes
    )
    if is_conditional:
        msg = (
            f"{KERNEL_PATH} conditionally compiles first_harness_conflict; "
            "the proof contract must attach to the unconditional definition"
        )
        raise BridgeError(msg)


def require_kernel_contract(text: str) -> None:
    """
    Check that the imported file declares the kernel and its contract.

    The contract must be a `cfg_attr(verus_keep_ghost, verus_spec(..))`
    attribute attached directly to `first_harness_conflict`. An occurrence in a
    comment, on an intervening item, or behind a predicate such as `any()`
    that never enables it is not evidence that Verus checks the
    postcondition. A conditionally compiled definition is refused because the
    proof build cannot tell which definition it verifies.

    Parameters
    ----------
    text : str
        The imported kernel file's text.
    """
    active = strip_comments(text)
    attributes = _first_harness_conflict_attributes(active)
    _require_contract_attributes(attributes)


def _fold_definition(active: str, function: str) -> int:
    """
    Return the start offset of the one definition of `function`.

    Parameters
    ----------
    active : str
        Comment-free kernel text.
    function : str
        Kernel function name to locate.

    Returns
    -------
    int
        Offset of the function's `fn` keyword in ``active``.

    Raises
    ------
    BridgeError
        Raised when `function` is absent or defined more than once.
    """
    pattern = re.compile(
        r"\bpub(?:\s*\([^)]*\))?\s+(?:const\s+)?fn\s+" + re.escape(function) + r"\b"
    )
    matches = list(pattern.finditer(active))
    if len(matches) != 1:
        msg = (
            f"{FOLD_KERNEL_PATH} must define {function} exactly once for the "
            f"proof root {FOLD_PROOF_ROOT}"
        )
        raise BridgeError(msg)
    return matches[0].start()


def _carries_fold_contract(
    attributes: list[str], body_pattern: re.Pattern[str]
) -> bool:
    """
    Return whether one attribute applies a fold contract with the exact body.

    Parameters
    ----------
    attributes : list[str]
        Attribute blocks attached directly to a fold kernel definition.
    body_pattern : re.Pattern[str]
        Exact postcondition-body pattern for the kernel function.

    Returns
    -------
    bool
        Whether a `verus_spec` attribute matches the exact body.
    """
    for attribute in attributes:
        contract_attribute = _CONTRACT_ATTRIBUTE.fullmatch(attribute)
        if contract_attribute is not None and body_pattern.fullmatch(
            contract_attribute.group("body")
        ):
            return True
    return False


def require_fold_contracts(text: str) -> None:
    """
    Check each fold kernel function carries its verified contract.

    Every function named in ``FOLD_CONTRACTS`` must be defined once and carry
    a ``cfg_attr(verus_keep_ghost, verus_spec(..ensures crate::spec::<name>..))``
    attribute attached directly to it.

    Raises
    ------
    BridgeError
        Raised when a fold kernel function is missing, duplicated, or lacks its
        ``verus_spec`` contract.
    """
    active = strip_comments(text)
    for function, contract in FOLD_CONTRACTS.items():
        start = _fold_definition(active, function)
        attributes = attached_attributes(active[:start])
        if not _carries_fold_contract(attributes, _FOLD_CONTRACT_BODIES[function]):
            msg = (
                f"{FOLD_KERNEL_PATH} does not attach the verified {contract} "
                f"(verus_spec) to {function}"
            )
            raise BridgeError(msg)
