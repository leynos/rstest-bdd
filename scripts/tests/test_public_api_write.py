"""Unit tests for the atomic recording write.

The gate replaces a recording only on ``make update-public-api``. A direct test
of :func:`write_atomic` can force the rename itself to fail, which the
process-level gate tests cannot reach deterministically.
"""

import os
import subprocess  # ruff: ignore[suspicious-subprocess-import] - starts a fixed test interpreter argv; no shell.
import sys
from pathlib import Path
from unittest import mock

import pytest
from public_api_write import write_atomic


def test_a_failed_replace_leaves_the_recording_and_no_temporary(
    tmp_path: Path,
) -> None:
    """A rename failure keeps the old recording and leaves no temp file."""
    recording = tmp_path / "surface.api"
    recording.write_text("original\n", encoding="utf-8")
    with (
        mock.patch.object(Path, "replace", side_effect=OSError("disk full")),
        pytest.raises(OSError, match="disk full"),
    ):
        write_atomic(recording, "replacement\n")
    assert recording.read_text(encoding="utf-8") == "original\n", (
        "a failed write must not alter the existing recording"
    )
    leftovers = [p.name for p in tmp_path.iterdir() if p.name != "surface.api"]
    assert not leftovers, f"a failed write must leave no temporary: {leftovers}"


def test_a_successful_replace_writes_the_new_bytes(tmp_path: Path) -> None:
    """A successful write replaces the recording with the new contents."""
    recording = tmp_path / "surface.api"
    recording.write_text("original\n", encoding="utf-8")
    write_atomic(recording, "replacement\n")
    assert recording.read_text(encoding="utf-8") == "replacement\n", (
        "a successful write must install the new contents"
    )


@pytest.mark.skipif(
    os.name != "posix",
    reason="Windows has no umask, so there is no mode to clear",
)
def test_write_succeeds_when_umask_clears_owner_write(tmp_path: Path) -> None:
    """A temporary made read-only by the umask is still written through its fd."""
    recording = tmp_path / "surface.api"
    scripts_dir = str(Path(__file__).resolve().parents[1])
    script = (
        "import os, sys\n"
        "from pathlib import Path\n"
        f"sys.path.insert(0, {scripts_dir!r})\n"
        "from public_api_write import write_atomic\n"
        "os.umask(0o222)\n"
        "write_atomic(Path(sys.argv[1]), 'replacement\\n')\n"
    )
    completed = subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - fixed test argv, no shell.
        [sys.executable, "-c", script, str(recording)],
        capture_output=True,
        text=True,
        check=False,
    )
    assert completed.returncode == 0, completed.stderr
    assert recording.read_text(encoding="utf-8") == "replacement\n", (
        "a restrictive umask must not stop the atomic replacement"
    )
