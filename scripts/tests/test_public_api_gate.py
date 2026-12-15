"""In-process tests for the gate orchestration in `public_api_gate`.

The process-level tests drive the whole script as a child, so coverage never
sees the orchestration lines. These tests call `run_gate`/`run_gates` in this
process with the subprocess seams (`_generate`, `published_diff`) replaced, so
the recorded, unrecorded, gate-error, and multi-surface paths are exercised.
"""

import typing as typ

import public_api_gate as gate
from public_api_commands import CommandError, GateConfiguration, PublicApiInvocation
from public_api_outcome import EXIT_GATE_ERROR, EXIT_OK, EXIT_UNRECORDED, GateOutcome

if typ.TYPE_CHECKING:
    from pathlib import Path

    import pytest

LISTING = "pub fn rstest_bdd::first\npub struct rstest_bdd::Second\n"
DIFF_CLEAN = """\
Removed items from the public API
=================================
(none)

Changed items in the public API
===============================
(none)

Added items to the public API
=============================
(none)
"""


def _invocation(root: Path, package: str = "rstest-bdd") -> PublicApiInvocation:
    """Build an invocation rooted at *root* for one package."""
    return PublicApiInvocation(
        root=root,
        cargo="cargo",
        toolchain="n",
        configuration=GateConfiguration(package=package, published_version="0.6.0"),
    )


def _record(root: Path, text: str) -> Path:
    """Write a recording and return its path."""
    path = root / "surface.api"
    path.write_text(text, encoding="utf-8")
    return path


def test_run_gate_reports_a_matching_surface(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A matching recording with a clean published diff exits zero."""
    monkeypatch.setattr(gate, "_generate", lambda *a: LISTING)
    monkeypatch.setattr(gate, "published_diff", lambda *a: DIFF_CLEAN)
    recorded = _record(tmp_path, LISTING)
    outcome = gate.run_gate(
        _invocation(tmp_path), recorded, update=False, tool_version="0"
    )
    assert outcome.exit_code == EXIT_OK, "a matching surface must pass"
    assert any("matches" in message for message in outcome.messages), (
        "the success must name the recording"
    )


def test_run_gate_reports_an_unrecorded_change(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A surface that differs from the recording exits 1 with a diff."""
    monkeypatch.setattr(gate, "_generate", lambda *a: LISTING + "pub fn new\n")
    monkeypatch.setattr(gate, "published_diff", lambda *a: DIFF_CLEAN)
    recorded = _record(tmp_path, LISTING)
    outcome = gate.run_gate(
        _invocation(tmp_path), recorded, update=False, tool_version="0"
    )
    assert outcome.exit_code == EXIT_UNRECORDED, "drift must be an unrecorded decision"
    assert any("differs" in message for message in outcome.messages), (
        "the drift must be reported"
    )
    assert any("make update-public-api" in m for m in outcome.messages), (
        "the remedy must be named"
    )


def test_run_gate_errors_when_the_recording_is_missing(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A missing recording is a gate error, not drift."""
    monkeypatch.setattr(gate, "_generate", lambda *a: LISTING)
    monkeypatch.setattr(gate, "published_diff", lambda *a: DIFF_CLEAN)
    missing = tmp_path / "absent.api"
    outcome = gate.run_gate(
        _invocation(tmp_path), missing, update=False, tool_version="0"
    )
    assert outcome.exit_code == EXIT_GATE_ERROR, "a missing recording is a gate error"


def test_run_gate_errors_when_the_published_diff_is_unparsable(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A published diff with no section heading is a gate error."""
    monkeypatch.setattr(gate, "_generate", lambda *a: LISTING)
    monkeypatch.setattr(gate, "published_diff", lambda *a: "no headings here\n")
    recorded = _record(tmp_path, LISTING)
    outcome = gate.run_gate(
        _invocation(tmp_path), recorded, update=False, tool_version="0"
    )
    assert outcome.exit_code == EXIT_GATE_ERROR, "an unparsable diff is a gate error"


def test_run_gate_reports_a_registry_failure(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A failed published command is a gate error naming the command."""
    monkeypatch.setattr(gate, "_generate", lambda *a: LISTING)

    def fail(*_: object) -> str:
        """Raise the command error the gate must translate."""
        raise CommandError(
            mode="diff", argv=("cargo", "diff"), returncode=1, stderr="boom"
        )

    monkeypatch.setattr(gate, "published_diff", fail)
    recorded = _record(tmp_path, LISTING)
    outcome = gate.run_gate(
        _invocation(tmp_path), recorded, update=False, tool_version="0"
    )
    assert outcome.exit_code == EXIT_GATE_ERROR, "a registry failure is a gate error"
    assert any("CARGO_NET_OFFLINE=false" in m for m in outcome.messages), (
        "the offline override must be named"
    )


def test_run_gate_update_records_the_surface(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """In update mode the recording is written with the generated surface."""
    monkeypatch.setattr(gate, "_generate", lambda *a: LISTING)
    recorded = tmp_path / "surface.api"
    outcome = gate.run_gate(
        _invocation(tmp_path), recorded, update=True, tool_version="0"
    )
    assert outcome.exit_code == EXIT_OK, "recording succeeds"
    assert recorded.read_text(encoding="utf-8") == LISTING, (
        "the recording must hold the generated surface"
    )


def test_run_gates_takes_the_highest_status(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The combined status is the worst of the per-surface outcomes."""
    match = _record(tmp_path, LISTING)
    missing = tmp_path / "absent.api"
    monkeypatch.setattr(gate, "_generate", lambda *a: LISTING)
    monkeypatch.setattr(gate, "published_diff", lambda *a: DIFF_CLEAN)

    def run_one(
        invocation: PublicApiInvocation, path: Path, **_: object
    ) -> GateOutcome:
        """Report success for an existing recording, an error otherwise."""
        code = EXIT_OK if path.exists() else EXIT_GATE_ERROR
        return GateOutcome(code, (f"{invocation.configuration.package}:{code}",))

    monkeypatch.setattr(gate, "run_gate", run_one)
    outcomes = gate.run_gates(
        (_invocation(tmp_path, "a"), _invocation(tmp_path, "b")),
        update=False,
        tool_version="0",
    )
    assert outcomes.exit_code == EXIT_GATE_ERROR, "the worst status wins"
    assert len(outcomes.messages) == 2, "both surfaces report"
    assert match.exists(), "the matching recording is untouched"
    assert not missing.exists(), "no missing recording is created"


def test_prelude_addition_carries_the_glob_import_warning(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """An added prelude item is reported with the changelog reminder."""
    prelude_line = "pub struct rstest_bdd::prelude::Slot\n"
    monkeypatch.setattr(gate, "_generate", lambda *a: LISTING + prelude_line)
    monkeypatch.setattr(gate, "published_diff", lambda *a: DIFF_CLEAN)
    recorded = _record(tmp_path, LISTING)
    outcome = gate.run_gate(
        _invocation(tmp_path), recorded, update=False, tool_version="0"
    )
    assert any(
        "prelude additions can break glob importers" in m for m in outcome.messages
    ), "the glob-import warning must be shown"


def test_update_replaces_an_unreadable_recording(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A recording that is not UTF-8 is replaced rather than blocking update."""
    monkeypatch.setattr(gate, "_generate", lambda *a: LISTING)
    recorded = tmp_path / "surface.api"
    recorded.write_bytes(b"\xff\xfe not utf-8")
    outcome = gate.run_gate(
        _invocation(tmp_path), recorded, update=True, tool_version="0"
    )
    assert outcome.exit_code == EXIT_OK, "an unreadable recording is replaced"
    assert recorded.read_text(encoding="utf-8") == LISTING, (
        "the new surface must be written"
    )


def test_unrecorded_with_a_published_failure_exits_two(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Drift plus a failed published comparison reports both and exits 2."""
    monkeypatch.setattr(gate, "_generate", lambda *a: LISTING + "pub fn new\n")

    def fail(*_: object) -> str:
        """Raise the registry command error."""
        raise CommandError(mode="diff", argv=("cargo",), returncode=1, stderr="net")

    monkeypatch.setattr(gate, "published_diff", fail)
    recorded = _record(tmp_path, LISTING)
    outcome = gate.run_gate(
        _invocation(tmp_path), recorded, update=False, tool_version="0"
    )
    assert outcome.exit_code == EXIT_GATE_ERROR, "a registry failure wins over drift"
    assert any("differs" in m for m in outcome.messages), "the drift is still reported"


def test_run_gate_refuses_an_empty_listing(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """An empty generated surface is a gate error, not a match."""
    monkeypatch.setattr(gate, "_generate", lambda *a: "   \n\n")
    recorded = _record(tmp_path, LISTING)
    outcome = gate.run_gate(
        _invocation(tmp_path), recorded, update=False, tool_version="0"
    )
    assert outcome.exit_code == EXIT_GATE_ERROR, "an empty surface is refused"


def test_run_gate_reports_a_wrong_tool_version(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A mismatched tool version is a gate error naming the install remedy."""
    from public_api_commands import ToolVersionError

    def wrong(*_: object) -> str:
        """Raise the version error the gate must translate."""
        raise ToolVersionError("0.53.0", "0.52.0")

    monkeypatch.setattr(gate, "check_tool_version", wrong)
    recorded = _record(tmp_path, LISTING)
    outcome = gate.run_gate(
        _invocation(tmp_path), recorded, update=False, tool_version="0"
    )
    assert outcome.exit_code == EXIT_GATE_ERROR, "a wrong version is a gate error"
    assert any("install the pinned tool" in m for m in outcome.messages), (
        "the install remedy must be named"
    )


def test_run_gate_update_writes_through_a_filesystem_guard(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A filesystem failure while recording is a gate error, not a crash."""
    monkeypatch.setattr(gate, "_generate", lambda *a: LISTING)

    def boom(*_: object, **__: object) -> None:
        """Simulate an unwritable recording directory."""
        message = "disk full"
        raise OSError(message)

    monkeypatch.setattr(gate, "write_atomic", boom)
    recorded = tmp_path / "surface.api"
    outcome = gate.run_gate(
        _invocation(tmp_path), recorded, update=True, tool_version="0"
    )
    assert outcome.exit_code == EXIT_GATE_ERROR, "a write failure is a gate error"
    assert any("could not read or write" in m for m in outcome.messages), (
        "the filesystem failure must be named"
    )
