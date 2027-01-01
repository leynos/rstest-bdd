"""Literal- and comment-shielding cases for the Verus kernel bridge check."""

import typing as typ

import outline_bridge_fixtures as fixtures
import pytest
from check_verus_kernel_bridge import BridgeError, check_bridge
from test_check_verus_kernel_bridge import _write_proof_import

if typ.TYPE_CHECKING:
    from pathlib import Path


def _literal_import_root(tmp_path: Path) -> None:
    """Replace the proof root with one whose import is only a string literal."""
    fixtures.write_tree(tmp_path)
    kernel = (
        "../../crates/rstest-bdd-macros/src/codegen/wrapper/args/"
        "harness_borrow/kernel.rs"
    )
    (tmp_path / "verus/harness_borrow/main.rs").write_text(
        'const EXAMPLE: &str = r##"\n'
        f'#[path = "{kernel}"]\n'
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


def test_doc_attribute_with_comment_shaped_text_is_accepted(tmp_path: Path) -> None:
    """A doc attribute containing comment-shaped text does not add a declaration."""
    _write_proof_import(
        tmp_path,
        '#[doc = "/* mod kernel; */"]\n'
        '#[path = "@PRODUCTION@"]\nmod kernel;\n\nfn main() {}\n',
    )

    check_bridge(tmp_path)


def test_brace_in_a_literal_does_not_close_the_verus_block(tmp_path: Path) -> None:
    """A `}` inside a doc attribute literal does not end the `verus!` block."""
    gated = fixtures.HARNESS_GATED_TYPES.replace(
        "verus! {\n\n",
        'verus! {\n\n#[doc = "/* } */"]\n',
    )
    fixtures.write_tree(
        tmp_path, preamble=gated + "\n" + fixtures.HARNESS_SHIPPED_TYPES
    )

    check_bridge(tmp_path)


def test_bracket_in_a_doc_literal_does_not_hide_a_conditional_import(
    tmp_path: Path,
) -> None:
    """A `[` inside a doc literal does not end attribute scanning early."""
    _write_proof_import(
        tmp_path,
        "#[cfg(any())]\n"
        '#[doc = "["]\n'
        '#[path = "@PRODUCTION@"]\n'
        "mod kernel;\n\nfn main() {}\n",
    )

    with pytest.raises(BridgeError, match="conditionally"):
        check_bridge(tmp_path)
