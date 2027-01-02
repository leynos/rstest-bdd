"""Behavioural contract for the published-GPUI staged crate modification times.

`cargo package` writes every archive member with a fixed 2006 modification
time. The fixture's restored target cache keys its fingerprints on those
mtimes, so staging must stamp the extracted files with the current time or
Cargo can treat a previous revision's rlib as fresh and link a stale
`rstest-bdd-patterns` against the newly staged macros. This module runs the
real `stage-published-gpui-e2e` target against a Cargo stand-in that supplies
an old-mtime archive and asserts the staged files carry a fresh mtime, with a
plain `tar -xzf` control showing the assertion fails without `-m`.

The stand-in's harness manifest is taken from the workspace's `gpui`
dependency, because the staging recipe's trailing check only accepts the
registry requirement the workspace actually declares. Pinning a literal
requirement here would make this unrelated mtime test fail whenever that
contract moves.
"""

import io
import os
import shutil
import stat
import subprocess  # ruff: ignore[suspicious-subprocess-import] - the test runs the trusted local Makefile and its own stand-in.
import tarfile
import tomllib
from itertools import starmap
from pathlib import Path

import pytest

REPO_ROOT = Path(__file__).resolve().parents[2]
VERSION = "0.7.0"

#: The 2006-07-24 modification time `cargo package` writes into every member.
OLD_MTIME = 1_155_370_000

#: The two packages the behavioural run stages.
PACKAGES = ("rstest-bdd-patterns", "rstest-bdd-harness-gpui")

#: A Cargo stand-in that copies the prepared archive into the package target.
_CARGO_STAND_IN = """\
#!/usr/bin/env sh
set -eu
target=""
package=""
while [ "$#" -gt 0 ]; do
    case "$1" in
        --target-dir) target="$2"; shift 2 ;;
        --package) package="$2"; shift 2 ;;
        *) shift ;;
    esac
done
mkdir -p "$target/package"
cp "$FAKE_STAGING_ARCHIVE" "$target/package/$package-$FAKE_STAGING_VERSION.crate"
"""


def _workspace_gpui_requirement() -> dict[str, object]:
    """Return the workspace's registry `gpui` dependency fields.

    Returns
    -------
    dict[str, object]
        The workspace manifest's `[workspace.dependencies.gpui]` table without
        the workspace-only `path` key, which `cargo package` strips.
    """
    manifest = tomllib.loads((REPO_ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    workspace = manifest["workspace"]
    gpui = workspace["dependencies"]["gpui"]
    return {key: value for key, value in gpui.items() if key != "path"}


def _harness_manifest() -> str:
    """Return a GPUI harness manifest the staging recipe's check accepts.

    Returns
    -------
    str
        A manifest whose `gpui` dependency mirrors the workspace registry
        requirement and names no path.
    """
    requirement = _workspace_gpui_requirement()
    lines = [
        "[package]\n",
        'name = "rstest-bdd-harness-gpui"\n',
        "\n",
        "[dependencies.gpui]\n",
    ]
    lines.extend(starmap(_toml_key_value, requirement.items()))
    return "".join(lines)


def _toml_key_value(key: str, value: object) -> str:
    """Format one TOML key/value assignment line."""
    match value:
        case bool():
            rendered = "true" if value else "false"
        case str():
            rendered = f'"{value}"'
        case [*items] if all(isinstance(item, str) for item in items):
            rendered = "[" + ", ".join(f'"{item}"' for item in items) + "]"
        case _:
            message = f"unsupported workspace gpui field {key!r}: {value!r}"
            raise TypeError(message)
    return f"{key} = {rendered}\n"


def _write_archive(archive: Path) -> None:
    """Write a `.crate` archive whose members carry the fixed package mtime.

    Parameters
    ----------
    archive : Path
        Destination path of the gzip-compressed tar archive.
    """
    members = (
        (
            f"rstest-bdd-patterns-{VERSION}/src/lib.rs",
            "pub fn marker() {}\n",
        ),
        (
            f"rstest-bdd-harness-gpui-{VERSION}/Cargo.toml",
            _harness_manifest(),
        ),
    )
    with tarfile.open(archive, "w:gz") as bundle:
        for name, text in members:
            data = text.encode("utf-8")
            info = tarfile.TarInfo(name)
            info.size = len(data)
            info.mtime = OLD_MTIME
            info.mode = 0o644
            bundle.addfile(info, io.BytesIO(data))


def _write_stand_in(bin_dir: Path) -> Path:
    """Create an executable Cargo stand-in and return its path.

    Parameters
    ----------
    bin_dir : Path
        Directory that receives the stand-in executable.

    Returns
    -------
    Path
        The stand-in path, passed to Make as `CARGO`.
    """
    bin_dir.mkdir(parents=True, exist_ok=True)
    stand_in = bin_dir / "cargo"
    stand_in.write_text(_CARGO_STAND_IN, encoding="utf-8")
    stand_in.chmod(stand_in.stat().st_mode | stat.S_IXUSR)
    return stand_in


def _run_staging(
    tmp_path: Path, makefile: Path | None = None
) -> tuple[subprocess.CompletedProcess[str], Path]:
    """Run the staging target against stand-in Cargo and temporary directories.

    Parameters
    ----------
    tmp_path : Path
        Test-owned directory that holds the archive, stand-in, and staged tree.
    makefile : Path | None
        Optional alternate Makefile; defaults to the repository Makefile.

    Returns
    -------
    tuple[subprocess.CompletedProcess[str], Path]
        The command result and the staged directory path.
    """
    archive = tmp_path / "fake.crate"
    _write_archive(archive)
    stand_in = _write_stand_in(tmp_path / "bin")
    stage_dir = tmp_path / "stage"
    package_dir = tmp_path / "package-target"
    make = shutil.which("make")
    assert make is not None, "make must be available to run the staging target"
    environment = os.environ.copy()
    environment["FAKE_STAGING_ARCHIVE"] = str(archive)
    environment["FAKE_STAGING_VERSION"] = VERSION
    argv = [make, "--no-print-directory"]
    if makefile is not None:
        argv.extend(["-f", str(makefile)])
    argv.extend([
        "stage-published-gpui-e2e",
        f"CARGO={stand_in}",
        f"PUBLISHED_GPUI_E2E_STAGE_DIR={stage_dir}",
        f"PUBLISHED_GPUI_E2E_PACKAGE_TARGET={package_dir}",
        f"PUBLISHED_GPUI_E2E_PACKAGES={' '.join(PACKAGES)}",
        f"PUBLISHED_GPUI_E2E_VERSION={VERSION}",
    ])
    result = subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - argv is this test's own trusted command.
        argv,
        cwd=REPO_ROOT,
        env=environment,
        capture_output=True,
        text=True,
        check=False,
        timeout=60,
    )
    return result, stage_dir


def test_staging_stamps_extracted_crates_with_the_current_time(
    tmp_path: Path,
) -> None:
    """Staging gives every extracted member a fresh modification time."""
    if os.name == "nt":
        pytest.skip("the staging stand-in is a POSIX shell script")
    result, stage_dir = _run_staging(tmp_path)
    assert result.returncode == 0, (
        f"staging target failed: stdout={result.stdout!r} stderr={result.stderr!r}"
    )
    staged = sorted(stage_dir.rglob("*"))
    files = [path for path in staged if path.is_file()]
    assert files, "staging must extract at least one file into the stage dir"
    stale = [path for path in files if path.stat().st_mtime <= OLD_MTIME + 86_400 * 365]
    assert not stale, (
        "staging must extract with tar -m so restored fixture targets cannot "
        f"treat previous-revision rlibs as fresh; stale files: {stale}"
    )


def test_removing_stamp_option_fails_the_freshness_control(tmp_path: Path) -> None:
    """Seeded fault: staging without `-m` leaves members at the old mtime."""
    if os.name == "nt":
        pytest.skip("the staging stand-in is a POSIX shell script")
    original = (REPO_ROOT / "Makefile").read_text(encoding="utf-8")
    mutated = original.replace("tar -xzmf ", "tar -xzf ")
    assert mutated != original, (
        "the Makefile must contain the tar -xzmf staging command"
    )
    control = tmp_path / "Makefile.control"
    control.write_text(mutated, encoding="utf-8")
    result, stage_dir = _run_staging(tmp_path, makefile=control)
    assert result.returncode == 0, (
        f"control staging failed: stdout={result.stdout!r} stderr={result.stderr!r}"
    )
    manifest = next(stage_dir.rglob("Cargo.toml"))
    assert manifest.stat().st_mtime <= OLD_MTIME + 86_400 * 365, (
        "stripping -m must leave the extracted member at the archive's fixed "
        "mtime, proving the freshness assertion detects the fault"
    )
