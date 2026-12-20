"""Tests for rendering structured public-API gate outcomes."""

from pathlib import Path

import pytest
from public_api_commands import CommandError, CommandFailure
from public_api_outcome import (
    DifferingSurface,
    GateReport,
    ListingFailure,
    PublishedCommandFailure,
    PublishedComparison,
    PublishedComparisonFailed,
    PublishedFailure,
    PublishedParseFailure,
    ToolVersionFailure,
)
from public_api_report import render_report
from public_api_surface import PublishedDiffError


def _render(*reports: GateReport) -> str:
    """Render structured reports into one searchable string."""
    return "\n".join(message for report in reports for message in render_report(report))


def _assert_contains(text: str, expected: tuple[str, ...]) -> None:
    """Assert that *text* carries every fragment in *expected*."""
    missing = [needle for needle in expected if needle not in text]
    assert not missing, f"rendered report is missing {missing}:\n{text}"


def test_listing_start_failure_suggests_installing_the_tool() -> None:
    """A command that never started points at the installed tool."""
    report = ListingFailure(
        outcome="could not be started",
        command="cargo public-api",
        stderr="file not found",
    )
    text = _render(report)
    _assert_contains(
        text,
        (
            "could not run cargo-public-api; is the pinned tool installed?",
            "cargo public-api",
            "file not found",
        ),
    )


def test_listing_timeout_does_not_suggest_installing_the_tool() -> None:
    """A command that started and timed out names the timeout only."""
    report = ListingFailure(
        outcome="timed out",
        command="cargo public-api",
        stderr="timed out after 1s",
    )
    text = _render(report)
    assert "could not run cargo-public-api: timed out" in text, (
        "the headline must name the timeout"
    )
    assert "is the pinned tool installed?" not in text, (
        "no install hint may be shown for a command that did start"
    )


def test_tool_version_failure_names_both_versions_and_the_remedy() -> None:
    """A version mismatch names expected, found, and the install command."""
    report = ToolVersionFailure(expected="0.53.0", found="0.52.0", pinned="0.53.0")
    text = _render(report)
    assert "0.53.0 is required, found 0.52.0" in text, (
        "both tool versions must be named"
    )
    assert "cargo install cargo-public-api --version 0.53.0" in text, (
        "the pinned install command must be shown"
    )


def test_published_exit_failure_names_the_offline_override() -> None:
    """A failed published command points at its registry override."""
    error = CommandError(
        mode="diff",
        argv=("cargo", "public-api", "diff", "0.6.0"),
        stderr="error: failed to download",
        failure=CommandFailure.from_exit(101),
    )
    report = PublishedComparisonFailed(
        package="rstest-bdd",
        baseline="0.6.0",
        failure=PublishedCommandFailure(error=error),
    )
    text = _render(report)
    _assert_contains(
        text,
        (
            "could not diff rstest-bdd against published 0.6.0",
            "CARGO_NET_OFFLINE=false",
            "failed to download",
        ),
    )


def test_published_timeout_does_not_blame_the_registry() -> None:
    """A timeout names itself rather than registry access."""
    error = CommandError.with_outcome(
        mode="diff",
        argv=("cargo", "public-api", "diff", "0.6.0"),
        stderr="timed out after 1s; the command's process tree was terminated",
        outcome="timed out",
    )
    report = PublishedComparisonFailed(
        package="rstest-bdd",
        baseline="0.6.0",
        failure=PublishedCommandFailure(error=error),
    )
    text = _render(report)
    assert "could not diff rstest-bdd against published 0.6.0: timed out:" in text, (
        "the headline must name the timeout"
    )
    assert "CARGO_NET_OFFLINE" not in text, (
        "a timeout must not be blamed on registry access"
    )


@pytest.mark.parametrize(
    ("package", "baseline"),
    [("rstest-bdd", "0.6.0"), ("rstest-bdd-patterns", "0.6.0-rc.1")],
)
def test_parse_failure_does_not_blame_the_registry(package: str, baseline: str) -> None:
    """Unreadable diff output must not send the operator to the network."""
    report = PublishedComparisonFailed(
        package=package,
        baseline=baseline,
        failure=PublishedParseFailure(error=PublishedDiffError("bad heading")),
    )
    text = _render(report)
    assert f"could not read the published comparison for {package}" in text, (
        "the parse failure must name the package that could not be read"
    )
    assert baseline in text, "the parse failure must name the published baseline"
    assert "CARGO_NET_OFFLINE" not in text, "a parse failure is not a registry problem"


def _differing_report(failure: PublishedFailure) -> DifferingSurface:
    """Build a differing surface carrying *failure* as its published result."""
    return DifferingSurface(
        package="rstest-bdd",
        recorded_path=Path("tools/public-api/rstest-bdd.api"),
        recorded="pub fn rstest_bdd::first\n",
        generated="pub fn rstest_bdd::second\n",
        prelude_additions=(),
        baseline="0.6.0",
        published=PublishedComparison(failure=failure),
    )


def test_differing_surface_keeps_the_command_failure_headline() -> None:
    """A registry failure keeps both its headline and its captured error."""
    error = CommandError(
        mode="diff",
        argv=("cargo", "public-api", "diff", "0.6.0"),
        stderr="error: failed to download",
        failure=CommandFailure.from_exit(101),
    )
    report = _differing_report(PublishedCommandFailure(error=error))
    text = _render(report)
    _assert_contains(
        text,
        (
            "public API differs from the recorded surface",
            "the published-release comparison also failed:",
            "could not diff rstest-bdd against published 0.6.0",
            "CARGO_NET_OFFLINE=false",
            "failed to download",
            "make update-public-api",
        ),
    )


def test_differing_surface_keeps_the_parse_failure_headline() -> None:
    """A parse failure keeps its headline as well as its detail."""
    failure = PublishedParseFailure(error=PublishedDiffError("bad heading"))
    text = _render(_differing_report(failure))
    _assert_contains(
        text,
        (
            "the published-release comparison also failed:",
            (
                "could not read the published comparison for rstest-bdd"
                " against published 0.6.0:"
            ),
            "could not parse the published diff for rstest-bdd: bad heading",
        ),
    )
