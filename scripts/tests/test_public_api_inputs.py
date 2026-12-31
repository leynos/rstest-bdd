"""Tests for the gate's generated-listing and published-diff input seams."""

import typing as typ
from unittest import mock

import public_api_inputs as inputs
import pytest
from public_api_cache import CacheEnvironment
from public_api_commands import CommandError, ToolVersionError
from public_api_configuration import GateConfiguration
from public_api_invocation import PublicApiInvocation
from public_api_outcome import (
    GenerationError,
    ListingFailure,
    PublishedCommandFailure,
    PublishedParseFailure,
    ToolVersionFailure,
)
from public_api_surface import PublishedDiffError

if typ.TYPE_CHECKING:
    from pathlib import Path

CACHE = CacheEnvironment(environment={}, home=None)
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


def _invocation(tmp_path: Path) -> PublicApiInvocation:
    """Build an invocation rooted at *tmp_path*."""
    return PublicApiInvocation(
        root=tmp_path,
        cargo="cargo",
        toolchain="nightly-test",
        configuration=GateConfiguration(
            package="rstest-bdd", published_version="0.6.0"
        ),
        environment={},
    )


def test_build_working_tree_listing_forwards_the_invocation_and_version(
    tmp_path: Path,
) -> None:
    """The version query and listing run with the configured version."""
    invocation = _invocation(tmp_path)
    versions: list[tuple[PublicApiInvocation, str]] = []
    listings: list[PublicApiInvocation] = []

    def check_version(candidate: PublicApiInvocation, expected: str) -> None:
        """Record the version request and report it as accepted."""
        versions.append((candidate, expected))

    def list_current(candidate: PublicApiInvocation) -> str:
        """Record the listing request and return its output."""
        listings.append(candidate)
        return "pub fn generated\n"

    with (
        mock.patch.object(inputs, "run_version_query", new=check_version),
        mock.patch.object(inputs, "run_listing", new=list_current),
    ):
        result = inputs.build_working_tree_listing(invocation, "0.53.0")
    assert result == "pub fn generated\n", "the listing output must be returned"
    assert versions == [(invocation, "0.53.0")], (
        "the pinned tool version must reach the version query"
    )
    assert listings == [invocation], "the listing must receive the invocation"


def test_build_working_tree_listing_translates_a_wrong_tool_version(
    tmp_path: Path,
) -> None:
    """A mismatched tool version becomes a structured generation failure."""

    def wrong(*_: object) -> None:
        """Raise the version error the input seam must translate."""
        raise ToolVersionError("0.53.0", "0.52.0")

    with (
        mock.patch.object(inputs, "run_version_query", wrong),
        pytest.raises(GenerationError) as raised,
    ):
        inputs.build_working_tree_listing(_invocation(tmp_path), "9.9.9")
    failure = raised.value.failure
    assert isinstance(failure, ToolVersionFailure), (
        "a version mismatch must be carried as ToolVersionFailure"
    )
    assert (failure.expected, failure.found, failure.pinned) == (
        "0.53.0",
        "0.52.0",
        "9.9.9",
    ), "the expected, found, and pinned versions must be preserved"


def test_build_working_tree_listing_translates_a_command_failure(
    tmp_path: Path,
) -> None:
    """A failed listing becomes a structured listing failure."""

    def fail(*_: object) -> str:
        """Raise the command error the input seam must translate."""
        raise CommandError.with_outcome(
            mode="listing",
            argv=("cargo", "public-api"),
            stderr="failure detail",
            outcome="timed out",
        )

    with (
        mock.patch.object(inputs, "run_version_query", return_value=None),
        mock.patch.object(inputs, "run_listing", fail),
        pytest.raises(GenerationError) as raised,
    ):
        inputs.build_working_tree_listing(_invocation(tmp_path), "0.53.0")
    failure = raised.value.failure
    assert isinstance(failure, ListingFailure), (
        "a command failure must be carried as ListingFailure"
    )
    assert failure.outcome == "timed out", "the command outcome must be preserved"
    assert failure.command == "cargo public-api", "the failed command must be preserved"
    assert failure.stderr == "failure detail", "the command stderr must survive"


def test_fetch_published_comparison_forwards_the_cache_and_parses(
    tmp_path: Path,
) -> None:
    """The published diff runs with the injected cache and parses its output."""
    invocation = _invocation(tmp_path)
    calls: list[tuple[PublicApiInvocation, CacheEnvironment]] = []

    def diff(candidate: PublicApiInvocation, cache: CacheEnvironment) -> str:
        """Record the diff request and return clean output."""
        calls.append((candidate, cache))
        return DIFF_CLEAN

    with mock.patch.object(inputs, "run_published_diff", new=diff):
        comparison = inputs.fetch_published_comparison(invocation, CACHE)
    assert comparison.failure is None, "clean output must produce no failure"
    assert comparison.diff is not None, "clean output must parse into a diff"
    assert calls == [(invocation, CACHE)], (
        "the published diff must receive the invocation and injected cache"
    )


def test_fetch_published_comparison_reports_a_command_failure(
    tmp_path: Path,
) -> None:
    """A command error becomes a structured published-command failure."""
    error = CommandError.with_outcome(
        mode="diff",
        argv=("cargo", "public-api", "diff", "0.6.0"),
        stderr="registry unavailable",
        outcome="failed with exit 101",
    )

    def fail(*_: object) -> str:
        """Raise the command error the input seam must translate."""
        raise error

    with mock.patch.object(inputs, "run_published_diff", new=fail):
        comparison = inputs.fetch_published_comparison(_invocation(tmp_path), CACHE)
    assert comparison.failed is True, "a command failure must mark the comparison"
    assert comparison.diff is None, "a failed comparison must not carry a diff"
    failure = comparison.failure
    assert isinstance(failure, PublishedCommandFailure), (
        "the command failure must keep its type"
    )
    assert failure.error is error, "the original command error must be preserved"


def test_fetch_published_comparison_reports_a_parse_failure(
    tmp_path: Path,
) -> None:
    """Unrecognized output becomes a structured parse failure."""

    def unparsable(*_: object) -> str:
        """Return output with no recognized section heading."""
        return "no headings here\n"

    with mock.patch.object(inputs, "run_published_diff", new=unparsable):
        comparison = inputs.fetch_published_comparison(_invocation(tmp_path), CACHE)
    assert comparison.failed is True, "unparsable output must mark the comparison"
    assert comparison.diff is None, "unparsable output must not carry a diff"
    failure = comparison.failure
    assert isinstance(failure, PublishedParseFailure), (
        "the parse failure must keep its type"
    )
    assert isinstance(failure.error, PublishedDiffError), (
        "the parse error must be the surface parser's error"
    )
