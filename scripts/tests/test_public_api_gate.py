"""In-process tests for the gate orchestration in `public_api_gate`.

The process-level tests drive the whole script as a child, so coverage never
sees the orchestration lines. These tests call `record_surface`,
`acquire_and_decide_surface`, `decide_surface`, `record_gates`, and
`acquire_and_decide_gates` in this process with the subprocess seams replaced,
so the recorded, unrecorded, gate-error, and multi-surface paths are exercised
without running Cargo.
"""

import typing as typ
from unittest import mock

import public_api_gate as gate
import public_api_inputs as inputs
from public_api_commands import CommandError, ToolVersionError
from public_api_gate_seams import (
    CACHE,
    DIFF_CLEAN,
    LISTING,
    check,
    invocation,
    record,
    stub,
)
from public_api_outcome import (
    EXIT_GATE_ERROR,
    EXIT_OK,
    EXIT_UNRECORDED,
    DifferingSurface,
    EmptyListing,
    FilesystemFailure,
    GateOutcome,
    GateSubject,
    MatchingSurface,
    MissingRecording,
    PublishedCommandFailure,
    PublishedComparison,
    PublishedComparisonFailed,
    RecordedSurface,
    ReplacedRecording,
    ToolVersionFailure,
)
from public_api_surface import parse_published_diff

if typ.TYPE_CHECKING:
    from pathlib import Path

    from public_api_invocation import PublicApiInvocation


def _raise_command_error(*_: object) -> str:
    """Raise the command error the gate must translate."""
    raise CommandError.with_outcome(
        mode="diff",
        argv=("cargo", "diff"),
        stderr="boom",
        outcome="failed with exit 1",
    )


def test_acquire_and_decide_surface_reports_a_matching_surface(tmp_path: Path) -> None:
    """A matching recording with a clean published diff exits zero."""
    outcome = check(record(tmp_path, LISTING))
    assert outcome.exit_code == EXIT_OK, "a matching surface must pass"
    assert isinstance(outcome.reports[0], MatchingSurface), (
        "the success must be a structured matching report"
    )
    assert outcome.reports[0].package == "rstest-bdd", (
        "the report must name the checked package"
    )


def test_acquire_and_decide_surface_forwards_package_version_and_cache(
    tmp_path: Path,
) -> None:
    """The generation and diff seams receive configured values and the cache."""
    recorded = record(tmp_path, LISTING)
    configured = invocation(
        tmp_path, package="rstest-bdd-patterns", published_version="1.4.0"
    )
    with stub() as calls:
        outcome = gate.acquire_and_decide_surface(
            configured, recorded, tool_version="9.9.9", cache=CACHE
        )
    assert outcome.exit_code == EXIT_OK, "a matching surface must pass"
    assert [call.configuration.package for call in calls.generated] == [
        "rstest-bdd-patterns"
    ], "the listing seam must receive the configured package"
    assert [expected for _, expected in calls.versions] == ["9.9.9"], (
        "the pinned tool version must reach the version query"
    )
    published_invocation, published_cache = calls.published[0]
    assert published_invocation.configuration.published_version == "1.4.0", (
        "the published diff seam must receive the configured version"
    )
    assert published_cache is CACHE, "the injected cache must reach the diff seam"
    assert published_invocation.diff_argv(tmp_path / "cache")[-2:] == (
        "diff",
        "1.4.0",
    ), "the diff argument must name the configured published version"


def test_acquire_and_decide_surface_reports_an_unrecorded_change(
    tmp_path: Path,
) -> None:
    """A surface that differs from the recording exits 1 with a diff."""
    outcome = check(record(tmp_path, LISTING), generated=LISTING + "pub fn new\n")
    assert outcome.exit_code == EXIT_UNRECORDED, "drift must be an unrecorded decision"
    report = outcome.reports[0]
    assert isinstance(report, DifferingSurface), "drift must be a structured report"
    assert report.generated == LISTING + "pub fn new\n", (
        "the report must carry the generated surface"
    )


def test_acquire_and_decide_surface_errors_when_the_recording_is_missing(
    tmp_path: Path,
) -> None:
    """A missing recording is a gate error, not drift."""
    with stub():
        outcome = gate.acquire_and_decide_surface(
            invocation(tmp_path),
            tmp_path / "absent.api",
            tool_version="0",
            cache=CACHE,
        )
    assert outcome.exit_code == EXIT_GATE_ERROR, "a missing recording is a gate error"
    assert isinstance(outcome.reports[0], MissingRecording), (
        "the missing recording must be reported structurally"
    )


def test_acquire_and_decide_surface_reports_unparsable_published_output(
    tmp_path: Path,
) -> None:
    """A published diff with no section heading is a gate error."""
    outcome = check(record(tmp_path, LISTING), published="no headings here\n")
    assert outcome.exit_code == EXIT_GATE_ERROR, "an unparsable diff is a gate error"
    report = outcome.reports[0]
    assert isinstance(report, PublishedComparisonFailed), (
        "the failed comparison must be a structured report"
    )


def test_acquire_and_decide_surface_reports_a_registry_failure(tmp_path: Path) -> None:
    """A failed published command is a gate error carrying the command error."""
    outcome = check(record(tmp_path, LISTING), published=_raise_command_error)
    assert outcome.exit_code == EXIT_GATE_ERROR, "a registry failure is a gate error"
    report = outcome.reports[0]
    assert isinstance(report, PublishedComparisonFailed), (
        "the failed command must be a structured report"
    )
    assert isinstance(report.failure, PublishedCommandFailure), (
        "the command failure must keep its type"
    )


def test_record_surface_records_the_surface(tmp_path: Path) -> None:
    """Recording writes the generated surface and reports the counts."""
    recorded = tmp_path / "surface.api"
    with stub():
        outcome = gate.record_surface(invocation(tmp_path), recorded, tool_version="0")
    assert outcome.exit_code == EXIT_OK, "recording succeeds"
    assert recorded.read_text(encoding="utf-8") == LISTING, (
        "the recording must hold the generated surface"
    )
    assert isinstance(outcome.reports[0], RecordedSurface), (
        "the update must report a structured recording"
    )
    assert outcome.reports[0].created is True, "a new recording reports creation"


def test_combined_status_is_the_highest_surface_status(tmp_path: Path) -> None:
    """The combined status is the worst of the per-surface outcomes."""

    def run_one(
        candidate: PublicApiInvocation,
        _recorded: Path,
        **__: object,
    ) -> GateOutcome:
        """Report success for package 'ok', an error for any other package."""
        package = candidate.configuration.package
        code = EXIT_OK if package == "ok" else EXIT_GATE_ERROR
        report = ToolVersionFailure(expected=package, found="", pinned="")
        return GateOutcome(code, (report,))

    invocations = (invocation(tmp_path, "ok"), invocation(tmp_path, "bad"))
    with mock.patch.object(gate, "acquire_and_decide_surface", run_one):
        outcome = gate.acquire_and_decide_gates(
            invocations, tool_version="0", cache=CACHE
        )
    assert outcome.exit_code == EXIT_GATE_ERROR, "the worst status wins"
    reports = [
        report for report in outcome.reports if isinstance(report, ToolVersionFailure)
    ]
    assert tuple(report.expected for report in reports) == ("ok", "bad"), (
        "both surfaces must report in order"
    )


def test_prelude_addition_is_carried_in_the_report(tmp_path: Path) -> None:
    """An added prelude item is carried for the changelog reminder."""
    outcome = check(
        record(tmp_path, LISTING),
        generated=LISTING + "pub struct rstest_bdd::prelude::Slot\n",
    )
    report = outcome.reports[0]
    assert isinstance(report, DifferingSurface), "drift must be a differing report"
    assert report.prelude_additions == ("pub struct rstest_bdd::prelude::Slot",), (
        "the prelude addition must be carried in the structured report"
    )


def test_record_surface_replaces_an_unreadable_recording(tmp_path: Path) -> None:
    """A recording that is not UTF-8 is replaced rather than blocking update."""
    recorded = tmp_path / "surface.api"
    recorded.write_bytes(b"\xff\xfe not utf-8")
    with stub():
        outcome = gate.record_surface(invocation(tmp_path), recorded, tool_version="0")
    assert outcome.exit_code == EXIT_OK, "an unreadable recording is replaced"
    assert recorded.read_text(encoding="utf-8") == LISTING, (
        "the new surface must be written"
    )
    assert isinstance(outcome.reports[0], ReplacedRecording), (
        "the replacement must retain the previous error"
    )


def test_unrecorded_with_a_published_failure_exits_two(tmp_path: Path) -> None:
    """Drift plus a failed published comparison reports both and exits 2."""
    outcome = check(
        record(tmp_path, LISTING),
        generated=LISTING + "pub fn new\n",
        published=_raise_command_error,
    )
    assert outcome.exit_code == EXIT_GATE_ERROR, "a registry failure wins over drift"
    report = outcome.reports[0]
    assert isinstance(report, DifferingSurface), "the drift report must survive"
    assert report.published.failure is not None, "the failure must be carried too"


def test_acquire_and_decide_surface_refuses_an_empty_listing(tmp_path: Path) -> None:
    """An empty generated surface is a gate error, not a match."""
    outcome = check(record(tmp_path, LISTING), generated="   \n\n")
    assert outcome.exit_code == EXIT_GATE_ERROR, "an empty surface is refused"
    assert isinstance(outcome.reports[0], EmptyListing), (
        "an empty listing must be reported structurally"
    )


def test_acquire_and_decide_surface_translates_a_generation_error(
    tmp_path: Path,
) -> None:
    """A version or listing failure becomes a structured gate error."""

    def wrong(*_: object) -> None:
        """Raise the version error the input seam must translate."""
        raise ToolVersionError("0.53.0", "0.52.0")

    recorded = record(tmp_path, LISTING)
    with mock.patch.object(inputs, "run_version_query", wrong):
        outcome = gate.acquire_and_decide_surface(
            invocation(tmp_path), recorded, tool_version="0", cache=CACHE
        )
    assert outcome.exit_code == EXIT_GATE_ERROR, "a wrong version is a gate error"
    report = outcome.reports[0]
    assert isinstance(report, ToolVersionFailure), (
        "the version mismatch must be structured"
    )
    assert (report.expected, report.found) == ("0.53.0", "0.52.0"), (
        "both versions must be preserved"
    )


def test_record_surface_writes_through_a_filesystem_guard(tmp_path: Path) -> None:
    """A filesystem failure while recording is a gate error, not a crash."""

    def boom(*_: object, **__: object) -> None:
        """Simulate an unwritable recording directory."""
        message = "disk full"
        raise OSError(message)

    recorded = tmp_path / "surface.api"
    with stub(), mock.patch.object(gate, "write_atomic", boom):
        outcome = gate.record_surface(invocation(tmp_path), recorded, tool_version="0")
    assert outcome.exit_code == EXIT_GATE_ERROR, "a write failure is a gate error"
    assert isinstance(outcome.reports[0], FilesystemFailure), (
        "the filesystem failure must be structured"
    )


def _tree_snapshot(root: Path) -> dict[Path, tuple[str, bytes, int]]:
    """Return every tree entry under *root* with its content and modification time."""
    snapshot: dict[Path, tuple[str, bytes, int]] = {}
    for path in root.rglob("*"):
        stat = path.stat()
        if path.is_dir():
            snapshot[path.relative_to(root)] = ("dir", b"", stat.st_mtime_ns)
        else:
            snapshot[path.relative_to(root)] = (
                "file",
                path.read_bytes(),
                stat.st_mtime_ns,
            )
    return snapshot


def test_read_only_decision_twice_writes_nothing(tmp_path: Path) -> None:
    """Repeated read-only decisions with unchanged recording write no file."""
    workspace = tmp_path / "workspace"
    workspace.mkdir()
    recorded = record(workspace, LISTING)
    subject = GateSubject(invocation(workspace).configuration, recorded)
    published = PublishedComparison(diff=parse_published_diff(DIFF_CLEAN))
    snapshot = _tree_snapshot(tmp_path)
    for _ in range(2):
        outcome = gate.decide_surface(subject, LISTING, published)
        assert outcome.exit_code == EXIT_OK, "the unchanged decision must pass"
        assert isinstance(outcome.reports[0], MatchingSurface), (
            "the decision must report a matching surface"
        )
    assert _tree_snapshot(tmp_path) == snapshot, (
        "the read-only decision must write no file"
    )


def test_acquire_and_decide_surface_passes_acquired_inputs_to_the_decision(
    tmp_path: Path,
) -> None:
    """The effectful check path hands pre-acquired inputs to the decision."""
    recorded = record(tmp_path, LISTING)
    expected = GateOutcome(EXIT_OK, ())
    seen: list[tuple[GateSubject, str, PublishedComparison]] = []

    def decide(
        subject: GateSubject,
        generated: str,
        published: PublishedComparison,
    ) -> GateOutcome:
        """Record the inputs the decision receives."""
        seen.append((subject, generated, published))
        return expected

    with stub(), mock.patch.object(gate, "decide_surface", decide):
        outcome = gate.acquire_and_decide_surface(
            invocation(tmp_path),
            recorded,
            tool_version="0",
            cache=CACHE,
        )
    assert outcome is expected, (
        "acquire_and_decide_surface must return the decision outcome"
    )
    assert len(seen) == 1, "the decision must run once"
    subject, generated, published = seen[0]
    assert subject.configuration == invocation(tmp_path).configuration, (
        "the decision must receive the configured subject"
    )
    assert subject.recorded_path == recorded, (
        "the decision must receive the recorded path"
    )
    assert generated == LISTING, "the decision must receive the generated listing"
    assert published.diff is not None, (
        "the decision must receive the parsed published comparison"
    )
