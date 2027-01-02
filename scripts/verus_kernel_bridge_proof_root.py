"""Locate the kernel file a proof root imports with ``#[path]``.

A proof root pins the kernel it verifies by importing it with a top-level,
unconditional ``mod kernel;`` declaration whose ``#[path]`` attribute names the
production source. Both the harness-borrow and name-allocation bridge checks
need to resolve that declaration, so the parsing lives here once. The caller
supplies the proof-root label for diagnostics, which keeps the shared helper
free of any one root's path.
"""

import dataclasses
import re
import typing as typ

from kernel_bridge_source import attached_attributes, comment_free_code, strip_comments
from verus_kernel_bridge_declarations import BridgeError, brace_depths

if typ.TYPE_CHECKING:
    from pathlib import Path


@dataclasses.dataclass(frozen=True, slots=True)
class DeclarationSource:
    """Proof-root source views used to inspect one kernel declaration.

    Attributes
    ----------
    proof_root : Path
        Repository-relative proof root naming this declaration, for errors.
    structural : str
        Comment-free, literal-blanked source text used for attribute scanning.
    active : str
        Comment-free source text with literals kept, used for attribute text.
    depths : list[int]
        Brace depth at each offset, so a nested declaration is refused.
    """

    proof_root: Path
    structural: str
    active: str
    depths: list[int]


def _kernel_declaration_path(
    source: DeclarationSource,
    declaration: re.Match[str],
) -> str | None:
    """
    Return the ``#[path]`` of one kernel module declaration.

    Parameters
    ----------
    source : DeclarationSource
        Proof-root source views for the declaration.
    declaration : re.Match[str]
        The ``mod kernel;`` declaration match.

    Returns
    -------
    str | None
        The declared path, or ``None`` when the declaration has none.

    Raises
    ------
    BridgeError
        Raised when the declaration is conditional or not top-level.
    """
    attributes = attached_attributes(
        source.structural[: declaration.start()],
        source.active[: declaration.start()],
    )
    if any(
        re.match(r"#\[\s*cfg(?:_attr)?\s*\(", attribute) for attribute in attributes
    ):
        msg = (
            f"{source.proof_root} imports kernel conditionally; the proof build "
            "import must be unconditional"
        )
        raise BridgeError(msg)
    if source.depths[declaration.start()] != 0:
        msg = f"{source.proof_root} imports kernel inside a nested scope"
        raise BridgeError(msg)
    for attribute in attributes:
        candidate = re.fullmatch(r'#\[\s*path\s*=\s*"([^"]+)"\s*\]', attribute)
        if candidate is not None:
            return candidate.group(1)
    return None


def single_kernel_declaration(proof_root: Path, text: str) -> str:
    """
    Return the declared path of the proof root's one kernel import.

    Parameters
    ----------
    proof_root : Path
        Repository-relative proof root, for error messages.
    text : str
        Raw proof root source text.

    Returns
    -------
    str
        The ``#[path]`` value of the single top-level kernel declaration.

    Raises
    ------
    BridgeError
        Raised when the proof root lacks exactly one valid top-level kernel
        declaration or its ``#[path]`` attribute is absent.
    """
    structural = comment_free_code(text)
    active = strip_comments(text)
    matches = list(re.finditer(r"\bmod\s+kernel\s*;", structural))
    if not matches:
        msg = f"{proof_root} does not import a module named kernel by #[path]"
        raise BridgeError(msg)
    source = DeclarationSource(
        proof_root=proof_root,
        structural=structural,
        active=active,
        depths=brace_depths(structural),
    )
    declared_paths = [
        _kernel_declaration_path(source, match) for match in matches
    ]
    if len(matches) > 1:
        msg = f"{proof_root} has multiple kernel module declarations"
        raise BridgeError(msg)
    declared_path = declared_paths[0]
    if declared_path is None:
        msg = f"{proof_root} does not import a module named kernel by #[path]"
        raise BridgeError(msg)
    return declared_path
