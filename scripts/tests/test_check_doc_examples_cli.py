"""CLI behaviour of the public-API documentation example checker.

The tests exercise ``main`` against temporary repository roots: exit codes,
the standard-error report, allowlist handling, and the ``--help`` option. The
parsing helpers have their own tests in ``test_check_doc_examples.py``.
"""

import typing as typ

import pytest
from check_doc_examples import app, main

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path


def write_crate(root: Path, files: cabc.Mapping[str, str]) -> None:
    """Write *files*, keyed by repository-relative path, beneath *root*."""
    for relative, content in files.items():
        target = root / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(content, encoding="utf-8")


def write_allowlist(root: Path, entries: cabc.Sequence[str]) -> None:
    """Write the checker allowlist beneath *root*."""
    allowlist = root / "scripts" / "doc-examples-allowlist.txt"
    allowlist.parent.mkdir(parents=True, exist_ok=True)
    allowlist.write_text("\n".join(entries) + "\n", encoding="utf-8")


UNDOCUMENTED_CRATE = {
    "crates/demo/src/lib.rs": """\
/// First.
pub fn first() {}

/// Second.
pub fn second() {}
""",
}

DOCUMENTED_CRATE = {
    "crates/demo/src/lib.rs": """\
/// First.
///
/// ```
/// demo::first();
/// ```
pub fn first() {}
""",
}

MIXED_CRATE = {
    "crates/demo/src/lib.rs": """\
/// First.
///
/// ```
/// demo::first();
/// ```
pub fn first() {}

/// Second.
pub fn second() {}
""",
}

FIRST_ID = "crates/demo/src/lib.rs:first"
SECOND_ID = "crates/demo/src/lib.rs:second"


def test_missing_examples_exit_one(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    """An undocumented public function fails the gate and is named."""
    write_crate(tmp_path, UNDOCUMENTED_CRATE)

    exit_code = main(root=tmp_path)
    captured = capsys.readouterr()

    assert exit_code == 1, f"expected exit 1, got {exit_code}: {captured.err}"
    assert "Public API functions without a fenced code example" in captured.err, (
        f"missing report heading: {captured.err}"
    )
    assert FIRST_ID in captured.err, f"first function not reported: {captured.err}"
    assert SECOND_ID in captured.err, f"second function not reported: {captured.err}"


@pytest.mark.parametrize(
    ("crate", "allowlist"),
    [
        (DOCUMENTED_CRATE, ()),
        (UNDOCUMENTED_CRATE, (FIRST_ID, SECOND_ID)),
    ],
    ids=["documented", "allowlisted"],
)
def test_clean_surface_exits_zero(
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    crate: cabc.Mapping[str, str],
    allowlist: cabc.Sequence[str],
) -> None:
    """A documented or fully allowlisted surface passes silently."""
    write_crate(tmp_path, crate)
    if allowlist:
        write_allowlist(tmp_path, allowlist)

    exit_code = main(root=tmp_path)
    captured = capsys.readouterr()

    assert exit_code == 0, f"expected exit 0, got {exit_code}: {captured.err}"
    assert not captured.err, f"expected no stderr, got: {captured.err}"


def test_stale_allowlist_entry_exits_one(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    """An entry whose item gained an example fails the gate and is named."""
    write_crate(tmp_path, MIXED_CRATE)
    write_allowlist(
        tmp_path,
        [SECOND_ID, FIRST_ID, "crates/demo/src/lib.rs:removed"],
    )

    exit_code = main(root=tmp_path)
    captured = capsys.readouterr()

    assert exit_code == 1, f"expected exit 1, got {exit_code}: {captured.err}"
    assert "Allowlist entries no longer match a missing example" in captured.err, (
        f"missing stale-entry heading: {captured.err}"
    )
    assert FIRST_ID in captured.err, (
        f"the documented item's entry should be stale: {captured.err}"
    )
    assert "crates/demo/src/lib.rs:removed" in captured.err, (
        f"the vanished item's entry should be stale: {captured.err}"
    )
    assert SECOND_ID not in captured.err, (
        f"the still-missing item should stay suppressed: {captured.err}"
    )
    assert "Public API functions without" not in captured.err, (
        f"no unlisted violation should be reported: {captured.err}"
    )


@pytest.mark.parametrize(
    ("relative", "diagnostic"),
    [
        pytest.param(
            "crates/demo/src/lib.rs", "could not read a Rust source file", id="source"
        ),
        pytest.param(
            "scripts/doc-examples-allowlist.txt",
            "could not read the allowlist",
            id="allowlist",
        ),
    ],
)
def test_non_utf8_file_exits_one(
    tmp_path: Path, capsys: pytest.CaptureFixture[str], relative: str, diagnostic: str
) -> None:
    """A non-UTF-8 source or allowlist fails with an actionable diagnostic."""
    if relative.endswith("allowlist.txt"):
        write_crate(tmp_path, DOCUMENTED_CRATE)
    target = tmp_path / relative
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_bytes(b"\xff\xfe")

    exit_code = main(root=tmp_path)
    captured = capsys.readouterr()

    assert exit_code == 1, f"expected exit 1, got {exit_code}: {captured.err}"
    assert diagnostic in captured.err, (
        f"missing {diagnostic!r} diagnostic: {captured.err}"
    )


@pytest.mark.parametrize(
    ("crate", "expected"),
    [
        (DOCUMENTED_CRATE, 0),
        (UNDOCUMENTED_CRATE, 1),
    ],
    ids=["clean", "violation"],
)
def test_command_boundary_propagates_exit_code(
    tmp_path: Path, crate: cabc.Mapping[str, str], expected: int
) -> None:
    """The Cyclopts entry point exits with the checker's status."""
    write_crate(tmp_path, crate)

    with pytest.raises(SystemExit) as raised:
        app([str(tmp_path)])

    assert raised.value.code == expected, (
        f"expected command exit {expected}, got {raised.value.code}"
    )


def test_missing_root_exits_one(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    """A repository root that does not exist fails instead of passing vacuously."""
    missing = tmp_path / "absent"

    exit_code = main(root=missing)
    captured = capsys.readouterr()

    assert exit_code == 1, f"expected exit 1, got {exit_code}: {captured.err}"
    assert "repository root is not a directory" in captured.err, (
        f"missing root diagnostic: {captured.err}"
    )


def test_help_exits_zero(capsys: pytest.CaptureFixture[str]) -> None:
    """``--help`` prints usage and exits successfully."""
    with pytest.raises(SystemExit) as raised:
        app(["--help"])

    captured = capsys.readouterr()

    assert raised.value.code == 0, f"--help should exit 0, got {raised.value.code}"
    assert "usage" in captured.out.lower(), f"help output missing usage: {captured.out}"
