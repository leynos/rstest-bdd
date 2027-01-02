"""Failure-driven coverage for the Verus step-pattern bridge check."""

import typing as typ

import pytest
from check_verus_step_pattern_bridge import BridgeError, check_bridge
from step_pattern_bridge_fixtures import (
    EXPORT_BLOCK,
    PROJECTION,
    PROJECTION_TWIN_BODY,
    SHIPPED_BODY,
    SHIPPED_FUNCTIONS,
    SHIPPED_PROJECTION,
    TWIN_BODY,
    write_proof_root,
    write_tree,
)

if typ.TYPE_CHECKING:
    from pathlib import Path


def test_matching_tree_passes(tmp_path: Path) -> None:
    """A fixture mirroring the real kernel and twins is accepted."""
    write_tree(tmp_path)

    check_bridge(tmp_path)


def test_missing_export_is_refused(tmp_path: Path) -> None:
    """A kernel that omits a verified re-export is refused."""
    kernel = (SHIPPED_BODY + "\n" + SHIPPED_FUNCTIONS + "\n" + EXPORT_BLOCK).replace(
        "    project_occurrences,\n", ""
    )
    write_tree(tmp_path, kernel=kernel)

    with pytest.raises(BridgeError, match="does not re-export"):
        check_bridge(tmp_path)


def test_statement_divergence_is_refused(tmp_path: Path) -> None:
    """A one-statement drift between shipped and twin is refused."""
    twin = TWIN_BODY.replace(
        "    let mut cursor = index;\n",
        "    let mut cursor = index;\n    let _ = bytes;\n",
    )
    write_tree(tmp_path, twin=twin)

    with pytest.raises(BridgeError, match="executable statements differ"):
        check_bridge(tmp_path)


def test_rustfmt_layout_difference_passes(tmp_path: Path) -> None:
    """A formatting-only layout difference between shipped and twin passes."""
    one_line_arm = (
        "        HintScan::Closed { start: hint_start, close: colon }"
        " => HintScan::Unterminated,\n"
    )
    twin = TWIN_BODY.replace(
        "    HintScan::Unterminated\n",
        "    match HintScan::Unterminated {\n"
        + one_line_arm
        + "        _ => HintScan::Unterminated,\n"
        "    }\n",
        1,
    )
    kernel = (SHIPPED_BODY + "\n" + SHIPPED_FUNCTIONS + "\n" + EXPORT_BLOCK).replace(
        "    HintScan::Unterminated\n",
        "    match HintScan::Unterminated {\n"
        "        HintScan::Closed {\n"
        "            start: hint_start,\n"
        "            close: colon,\n"
        "        } => HintScan::Unterminated,\n"
        "        _ => HintScan::Unterminated,\n"
        "    }\n",
        1,
    )
    write_tree(tmp_path, kernel=kernel, twin=twin)

    check_bridge(tmp_path)


def test_parameter_trailing_comma_layout_passes(tmp_path: Path) -> None:
    """A single-line shipped signature matches a multi-line trailing-comma twin."""
    shipped = SHIPPED_PROJECTION.replace(
        "pub(crate) fn project_occurrences(\n"
        "    tokens: &[Token],\n"
        ") -> (Vec<PlaceholderOccurrence>, Vec<String>) {",
        "pub(crate) fn project_occurrences(tokens: &[Token])"
        " -> (Vec<PlaceholderOccurrence>, Vec<String>) {",
    )
    write_tree(tmp_path, projection=shipped)

    check_bridge(tmp_path)


def test_parameter_divergence_is_refused(tmp_path: Path) -> None:
    """A changed parameter list between shipped and twin is refused."""
    twin = TWIN_BODY.replace(
        "pub fn skip_whitespace(bytes: &[u8], index: usize)",
        "pub fn skip_whitespace(bytes: &[u8], start: usize)",
    )
    write_tree(tmp_path, twin=twin)

    with pytest.raises(BridgeError, match="parameters differ"):
        check_bridge(tmp_path)


def test_enum_divergence_is_refused(tmp_path: Path) -> None:
    """A changed variant between shipped and twin enums is refused."""
    twin = TWIN_BODY.replace(
        "    Unterminated,\n}", "    Unterminated,\n    Extra,\n}", 1
    )
    write_tree(tmp_path, twin=twin)

    with pytest.raises(BridgeError, match="PlaceholderScan differs"):
        check_bridge(tmp_path)


def test_projection_divergence_is_refused(tmp_path: Path) -> None:
    """A changed projection step in the twin is refused."""
    projection_twin = PROJECTION_TWIN_BODY.replace(
        "distinct.push(name.clone());", "distinct.pop();"
    )
    write_tree(tmp_path, projection_twin=projection_twin)

    with pytest.raises(
        BridgeError, match="project_occurrences executable statements differ"
    ):
        check_bridge(tmp_path)


@pytest.mark.parametrize(
    ("template", "expected_error"),
    [
        (
            '#[cfg(any())]\n#[path = "{relative}"]\nmod kernel;\n\nfn main() {}\n',
            "conditionally",
        ),
        (
            (
                "#[cfg(any())]\nconst UNUSED: usize = 0;\n\n"
                '#[path = "{relative}"]\nmod kernel;\n\nfn main() {}\n'
            ),
            None,
        ),
        (
            (
                'const DECOY: &str = r#"#[path = "{relative}"]"#;\n'
                "mod kernel;\n\nfn main() {}\n"
            ),
            r"by \#\[path\]",
        ),
    ],
)
def test_kernel_attribute_parsing(
    tmp_path: Path, template: str, expected_error: str | None
) -> None:
    """Only the single unconditional `#[path]` attached to `mod kernel` counts."""
    kernel_path = write_tree(tmp_path)
    write_proof_root(tmp_path, kernel_path, template)
    if expected_error is None:
        check_bridge(tmp_path)
        return
    with pytest.raises(BridgeError, match=expected_error):
        check_bridge(tmp_path)


def test_renamed_path_is_refused(tmp_path: Path) -> None:
    """A proof root pointing at a copied kernel is refused."""
    kernel_path = write_tree(tmp_path)
    copy = tmp_path / "elsewhere/kernel.rs"
    copy.parent.mkdir()
    copy.write_text(kernel_path.read_text(encoding="utf-8"), encoding="utf-8")
    write_proof_root(
        tmp_path,
        copy,
        '#[path = "{relative}"]\nmod kernel;\n\nfn main() {}\n',
    )

    with pytest.raises(BridgeError, match="expected"):
        check_bridge(tmp_path)


def test_missing_projection_module_is_refused(tmp_path: Path) -> None:
    """A tree without the production projection module is refused."""
    write_tree(tmp_path)
    (tmp_path / PROJECTION).unlink()

    with pytest.raises(
        BridgeError, match="production projection module does not exist"
    ):
        check_bridge(tmp_path)


def test_constant_divergence_is_refused(tmp_path: Path) -> None:
    """A changed brace constant in the scan twin is refused."""
    twin = TWIN_BODY.replace(
        "const OPEN_BRACE: u8 = b'{';", "const OPEN_BRACE: u8 = b'[';"
    )
    write_tree(tmp_path, twin=twin)

    with pytest.raises(BridgeError, match="OPEN_BRACE differs"):
        check_bridge(tmp_path)


def test_projection_enum_divergence_is_refused(tmp_path: Path) -> None:
    """A changed `Token` variant in the projection twin is refused."""
    projection_twin = PROJECTION_TWIN_BODY.replace(
        "    CloseBrace { index: usize },\n",
        "    CloseBrace { index: usize },\n    Extra,\n",
    )
    write_tree(tmp_path, projection_twin=projection_twin)

    with pytest.raises(BridgeError, match="Token differs"):
        check_bridge(tmp_path)


def test_projection_struct_divergence_is_refused(tmp_path: Path) -> None:
    """A changed `PlaceholderOccurrence` field in the projection twin is refused."""
    projection_twin = PROJECTION_TWIN_BODY.replace(
        "    pub start: usize,\n", "    pub offset: usize,\n"
    )
    write_tree(tmp_path, projection_twin=projection_twin)

    with pytest.raises(BridgeError, match="PlaceholderOccurrence differs"):
        check_bridge(tmp_path)


def test_shipped_projection_divergence_is_refused(tmp_path: Path) -> None:
    """A changed shipped projection that the twin does not match is refused."""
    projection = SHIPPED_PROJECTION.replace(
        "occurrences.push(PlaceholderOccurrence {",
        "occurrences.clear();\n            occurrences.push(PlaceholderOccurrence {",
    )
    write_tree(tmp_path, projection=projection)

    with pytest.raises(
        BridgeError, match="project_occurrences executable statements differ"
    ):
        check_bridge(tmp_path)


def test_helper_divergence_is_refused(tmp_path: Path) -> None:
    """A changed `name_is_recorded` step in the projection twin is refused."""
    projection_twin = PROJECTION_TWIN_BODY.replace(
        "            return true;\n        }\n        index += 1;\n    }\n    false",
        "            return false;\n        }\n        index += 1;\n    }\n    false",
    )
    write_tree(tmp_path, projection_twin=projection_twin)

    with pytest.raises(
        BridgeError, match="name_is_recorded executable statements differ"
    ):
        check_bridge(tmp_path)


def test_missing_projection_function_is_refused(tmp_path: Path) -> None:
    """A projection twin that omits a required function is refused."""
    projection_twin = PROJECTION_TWIN_BODY.replace(
        "pub fn name_is_recorded(names: &[String], name: &str) -> (result: bool)\n"
        "    ensures true,\n{\n"
        "    let mut index: usize = 0;\n"
        "    while index < names.len() {\n"
        "        if names[index].as_str() == name {\n"
        "            return true;\n"
        "        }\n"
        "        index += 1;\n"
        "    }\n"
        "    false\n}\n\n",
        "",
    )
    write_tree(tmp_path, projection_twin=projection_twin)

    with pytest.raises(BridgeError, match="does not define name_is_recorded"):
        check_bridge(tmp_path)
