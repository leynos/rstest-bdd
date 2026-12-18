"""In-process tests for the gate orchestration in `public_api_gate`.

The process-level tests drive the whole script as a child, so coverage never
sees the orchestration lines. These tests call `run_gate`/`run_gates` in this
process with the subprocess seams (`_generate`, `published_diff`) replaced, so
the recorded, unrecorded, gate-error, and multi-surface paths are exercised.
"""

import collections.abc as cabc
import contextlib
import typing as typ
from unittest import mock

import public_api_gate as gate
import pytest
from public_api_commands import CommandError, PublicApiInvocation, ToolVersionError
from public_api_configuration import GateConfiguration
from public_api_outcome import EXIT_GATE_ERROR, EXIT_OK, EXIT_UNRECORDED, GateOutcome

if typ.TYPE_CHECKING:
    from pathlib import Path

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
type PublishedAnswer = str | cabc.Callable[..., str]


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


@contextlib.contextmanager
def _stub(
    *,
    generated: str = LISTING,
    published: PublishedAnswer = DIFF_CLEAN,
) -> cabc.Generator[None]:
    """Replace the two subprocess seams with fixed answers.

    A callable *published* is installed as-is, so a seam that raises the
    registry error keeps raising it.
    """
    published_patch = (
        mock.patch.object(gate, "published_diff", new=published)
        if callable(published)
        else mock.patch.object(gate, "published_diff", return_value=published)
    )
    with mock.patch.object(gate, "_generate", return_value=generated), published_patch:
        yield


def _check(
    recorded: Path,
    *,
    generated: str = LISTING,
    published: PublishedAnswer = DIFF_CLEAN,
) -> GateOutcome:
    """Run one check-mode gate with the seams replaced."""
    with _stub(generated=generated, published=published):
        return gate.run_gate(
            _invocation(recorded.parent), recorded, update=False, tool_version="0"
        )


def _raise_command_error(*_: object) -> str:
    """Raise the command error the gate must translate."""
    raise CommandError(mode="diff", argv=("cargo", "diff"), returncode=1, stderr="boom")


def test_run_gate_reports_a_matching_surface(tmp_path: Path) -> None:
    """A matching recording with a clean published diff exits zero."""
    outcome = _check(_record(tmp_path, LISTING))
    assert outcome.exit_code == EXIT_OK, "a matching surface must pass"
    assert any("matches" in message for message in outcome.messages), (
        "the success must name the recording"
    )


def test_run_gate_reports_an_unrecorded_change(tmp_path: Path) -> None:
    """A surface that differs from the recording exits 1 with a diff."""
    outcome = _check(_record(tmp_path, LISTING), generated=LISTING + "pub fn new\n")
    assert outcome.exit_code == EXIT_UNRECORDED, "drift must be an unrecorded decision"
    assert any("differs" in message for message in outcome.messages), (
        "the drift must be reported"
    )
    assert any("make update-public-api" in m for m in outcome.messages), (
        "the remedy must be named"
    )


def test_run_gate_errors_when_the_recording_is_missing(tmp_path: Path) -> None:
    """A missing recording is a gate error, not drift."""
    with _stub():
        outcome = gate.run_gate(
            _invocation(tmp_path),
            tmp_path / "absent.api",
            update=False,
            tool_version="0",
        )
    assert outcome.exit_code == EXIT_GATE_ERROR, "a missing recording is a gate error"


def test_run_gate_errors_when_the_published_diff_is_unparsable(
    tmp_path: Path,
) -> None:
    """A published diff with no section heading is a gate error."""
    outcome = _check(_record(tmp_path, LISTING), published="no headings here\n")
    assert outcome.exit_code == EXIT_GATE_ERROR, "an unparsable diff is a gate error"


def test_run_gate_reports_a_registry_failure(tmp_path: Path) -> None:
    """A failed published command is a gate error naming the command."""
    outcome = _check(_record(tmp_path, LISTING), published=_raise_command_error)
    assert outcome.exit_code == EXIT_GATE_ERROR, "a registry failure is a gate error"
    assert any("CARGO_NET_OFFLINE=false" in m for m in outcome.messages), (
        "the offline override must be named"
    )


def test_a_parse_failure_does_not_blame_the_registry(tmp_path: Path) -> None:
    """Unreadable diff output must not send the operator to the network."""
    outcome = _check(_record(tmp_path, LISTING), published="no headings here\n")
    assert outcome.exit_code == EXIT_GATE_ERROR, "a parse failure is a gate error"
    assert not any("CARGO_NET_OFFLINE" in m for m in outcome.messages), (
        "a parse failure is not a registry problem"
    )
    assert any(
        "could not read the published comparison" in m for m in outcome.messages
    ), "the parse failure must name what failed"


def test_run_gate_update_records_the_surface(tmp_path: Path) -> None:
    """In update mode the recording is written with the generated surface."""
    recorded = tmp_path / "surface.api"
    with mock.patch.object(gate, "_generate", return_value=LISTING):
        outcome = gate.run_gate(
            _invocation(tmp_path), recorded, update=True, tool_version="0"
        )
    assert outcome.exit_code == EXIT_OK, "recording succeeds"
    assert recorded.read_text(encoding="utf-8") == LISTING, (
        "the recording must hold the generated surface"
    )


def test_run_gates_takes_the_highest_status(tmp_path: Path) -> None:
    """The combined status is the worst of the per-surface outcomes."""

    def run_one(
        invocation: PublicApiInvocation, path: Path, **_: object
    ) -> GateOutcome:
        """Report success for package 'ok', an error for any other package."""
        package = invocation.configuration.package
        code = EXIT_OK if package == "ok" else EXIT_GATE_ERROR
        return GateOutcome(code, (f"{package}:{code}",))

    with mock.patch.object(gate, "run_gate", run_one):
        outcomes = gate.run_gates(
            (_invocation(tmp_path, "ok"), _invocation(tmp_path, "bad")),
            update=False,
            tool_version="0",
        )
    assert outcomes.exit_code == EXIT_GATE_ERROR, "the worst status wins"
    assert len(outcomes.messages) == 2, "both surfaces report"
    assert "ok:0" in outcomes.messages, "the passing surface reports success"
    assert "bad:2" in outcomes.messages, "the failing surface reports its error"


def test_prelude_addition_carries_the_glob_import_warning(tmp_path: Path) -> None:
    """An added prelude item is reported with the changelog reminder."""
    outcome = _check(
        _record(tmp_path, LISTING),
        generated=LISTING + "pub struct rstest_bdd::prelude::Slot\n",
    )
    assert any(
        "prelude additions can break glob importers" in m for m in outcome.messages
    ), "the glob-import warning must be shown"


def test_update_replaces_an_unreadable_recording(tmp_path: Path) -> None:
    """A recording that is not UTF-8 is replaced rather than blocking update."""
    recorded = tmp_path / "surface.api"
    recorded.write_bytes(b"\xff\xfe not utf-8")
    with mock.patch.object(gate, "_generate", return_value=LISTING):
        outcome = gate.run_gate(
            _invocation(tmp_path), recorded, update=True, tool_version="0"
        )
    assert outcome.exit_code == EXIT_OK, "an unreadable recording is replaced"
    assert recorded.read_text(encoding="utf-8") == LISTING, (
        "the new surface must be written"
    )


def test_unrecorded_with_a_published_failure_exits_two(tmp_path: Path) -> None:
    """Drift plus a failed published comparison reports both and exits 2."""
    outcome = _check(
        _record(tmp_path, LISTING),
        generated=LISTING + "pub fn new\n",
        published=_raise_command_error,
    )
    assert outcome.exit_code == EXIT_GATE_ERROR, "a registry failure wins over drift"
    assert any("differs" in m for m in outcome.messages), "the drift is still reported"


def test_run_gate_refuses_an_empty_listing(tmp_path: Path) -> None:
    """An empty generated surface is a gate error, not a match."""
    outcome = _check(_record(tmp_path, LISTING), generated="   \n\n")
    assert outcome.exit_code == EXIT_GATE_ERROR, "an empty surface is refused"


def test_run_gate_reports_a_wrong_tool_version(tmp_path: Path) -> None:
    """A mismatched tool version is a gate error naming the install remedy."""

    def wrong(*_: object) -> str:
        """Raise the version error the gate must translate."""
        raise ToolVersionError("0.53.0", "0.52.0")

    recorded = _record(tmp_path, LISTING)
    with mock.patch.object(gate, "check_tool_version", wrong):
        outcome = gate.run_gate(
            _invocation(tmp_path), recorded, update=False, tool_version="0"
        )
    assert outcome.exit_code == EXIT_GATE_ERROR, "a wrong version is a gate error"
    assert any("install the pinned tool" in m for m in outcome.messages), (
        "the install remedy must be named"
    )


def test_run_gate_update_writes_through_a_filesystem_guard(tmp_path: Path) -> None:
    """A filesystem failure while recording is a gate error, not a crash."""

    def boom(*_: object, **__: object) -> None:
        """Simulate an unwritable recording directory."""
        message = "disk full"
        raise OSError(message)

    recorded = tmp_path / "surface.api"
    with (
        mock.patch.object(gate, "_generate", return_value=LISTING),
        mock.patch.object(gate, "write_atomic", boom),
    ):
        outcome = gate.run_gate(
            _invocation(tmp_path), recorded, update=True, tool_version="0"
        )
    assert outcome.exit_code == EXIT_GATE_ERROR, "a write failure is a gate error"
    assert any("could not read or write" in m for m in outcome.messages), (
        "the filesystem failure must be named"
    )


@pytest.mark.parametrize(
    "case",
    [
        (
            "could not be started",
            "could not run cargo-public-api; is the pinned tool installed?",
            "is the pinned tool installed?",
        ),
        ("timed out", "could not run cargo-public-api: timed out", ""),
    ],
    ids=["start-failure", "timeout"],
)
def test_generation_failure_headline_uses_the_command_outcome(
    tmp_path: Path,
    case: tuple[str, str, str],
) -> None:
    """Only a start failure suggests installing the pinned tool."""
    outcome, headline, expected_hint = case

    def fail(*_: object) -> str:
        """Raise a failure carrying *outcome* from the listing command."""
        raise CommandError.with_outcome(
            mode="listing",
            argv=("cargo", "public-api"),
            stderr="failure detail",
            outcome=outcome,
        )

    with (
        mock.patch.object(gate, "check_tool_version", return_value=None),
        mock.patch.object(gate, "current_listing", fail),
    ):
        result = gate.run_gate(
            _invocation(tmp_path),
            tmp_path / "surface.api",
            update=True,
            tool_version="0",
        )
    assert result.exit_code == EXIT_GATE_ERROR, "a failed listing is a gate error"
    assert headline in result.messages, "the headline must name how the command failed"
    joined = " ".join(result.messages)
    if expected_hint:
        assert expected_hint in joined, "the start-failure hint must be shown"
    else:
        assert "is the pinned tool installed?" not in joined, (
            "no install hint may be shown for a command that did start"
        )


def test_a_timed_out_published_diff_does_not_blame_the_registry(
    tmp_path: Path,
) -> None:
    """A timeout names itself rather than registry access and the offline override."""

    def slow(*_: object) -> str:
        """Raise the timeout the gate must report as its own cause."""
        raise CommandError.with_outcome(
            mode="diff",
            argv=("cargo", "public-api", "diff", "0.6.0"),
            stderr="timed out after 1s; the command's process tree was terminated",
            outcome="timed out",
        )

    outcome = _check(_record(tmp_path, LISTING), published=slow)
    assert outcome.exit_code == EXIT_GATE_ERROR, "a timeout is a gate error"
    assert any(
        "could not diff rstest-bdd against published 0.6.0: timed out:" in message
        for message in outcome.messages
    ), "the headline must name the timeout"
    assert not any("CARGO_NET_OFFLINE" in message for message in outcome.messages), (
        "a timeout must not be blamed on registry access"
    )
