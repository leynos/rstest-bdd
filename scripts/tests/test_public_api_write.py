"""Unit tests for the atomic recording write.

The gate replaces a recording only on ``make update-public-api``. A direct test
of :func:`write_atomic` can force the rename itself to fail, which the
process-level gate tests cannot reach deterministically.
"""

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
