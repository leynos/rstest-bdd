"""Attribute parsing regression tests for the Verus step-pattern bridge."""

import typing as typ

import pytest
from check_verus_step_pattern_bridge import check_bridge
from test_check_verus_step_pattern_bridge import (
    PROOF_ROOT,
    write_proof_root,
    write_tree,
)

if typ.TYPE_CHECKING:
    from pathlib import Path


@pytest.mark.parametrize(
    "doc_attribute",
    ['#[doc = "]"]\n', '#[doc = "["]\n', '#[doc = "\\"]"]\n'],
)
def test_doc_attribute_brackets_are_not_structural(
    tmp_path: Path, doc_attribute: str
) -> None:
    """A quoted bracket in `#[doc]` does not hide the attached `#[path]`."""
    kernel_path = write_tree(tmp_path)
    template = (
        '#[path = "{relative}"]\n' + doc_attribute + "mod kernel;\n\nfn main() {}\n"
    )
    write_proof_root(tmp_path, kernel_path, template)
    assert (tmp_path / PROOF_ROOT).is_file(), "the proof root fixture was not written"

    check_bridge(tmp_path)
