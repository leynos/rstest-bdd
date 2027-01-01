"""Literal- and comment-shielding cases for the DocString bridge check."""

import typing as typ

import pytest
from check_docstring_kernel_bridge import BridgeError, check_bridge
from test_check_docstring_kernel_bridge import (
    PROOF_ROOT,
    _write_proof_import,
    write_tree,
)

if typ.TYPE_CHECKING:
    from pathlib import Path


def _literal_import_root(tmp_path: Path) -> None:
    """Replace the proof root with one whose import is only a string literal."""
    write_tree(tmp_path)
    (tmp_path / PROOF_ROOT).write_text(
        'const EXAMPLE: &str = r##"\n'
        '#[path = "../../crates/rstest-bdd-patterns/src/docstring/kernel.rs"]\n'
        "mod kernel;\n"
        '"##;\n'
        "fn main() {}\n",
        encoding="utf-8",
    )


def test_declaration_text_inside_a_literal_is_refused(tmp_path: Path) -> None:
    """A proof root whose import appears only in a string literal is refused."""
    _literal_import_root(tmp_path)

    with pytest.raises(BridgeError, match="does not import a module named kernel"):
        check_bridge(tmp_path)


def test_doc_attribute_with_declaration_text_is_accepted(tmp_path: Path) -> None:
    """A doc attribute containing comment-shaped text does not add a declaration."""
    _write_proof_import(
        tmp_path,
        '#[doc = "/* mod kernel; */"]\n'
        '#[path = "@PRODUCTION@"]\nmod kernel;\n\nfn main() {}\n',
    )

    check_bridge(tmp_path)
