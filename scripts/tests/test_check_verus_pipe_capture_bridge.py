"""Failure-driven coverage for the pipe-capture Verus bridge check."""

from pathlib import Path

import pytest
from check_verus_pipe_capture_bridge import BridgeError, check_bridge


def test_missing_proof_root_is_refused(tmp_path: Path) -> None:
    """A proof tree without its root fails with a named error."""
    with pytest.raises(BridgeError, match="proof root does not exist"):
        check_bridge(tmp_path)


def test_bridge_check_accepts_repository() -> None:
    """The repository's production kernel agrees with its proof root."""
    repo = Path(__file__).resolve().parents[2]
    check_bridge(repo)
