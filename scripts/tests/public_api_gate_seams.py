"""Replaced subprocess seams shared by the gate's in-process tests.

The gate tests exercise orchestration without running Cargo by replacing the
input seams in :mod:`public_api_inputs` and recording the values each seam
receives. The helpers here build invocations and recordings and provide a
check-mode entry point over those seams.
"""

import collections.abc as cabc
import contextlib
import dataclasses
import typing as typ
from unittest import mock

import public_api_gate as gate
import public_api_inputs as inputs
from public_api_cache import CacheEnvironment
from public_api_configuration import GateConfiguration
from public_api_invocation import PublicApiInvocation

if typ.TYPE_CHECKING:
    from pathlib import Path

    from public_api_outcome import GateOutcome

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
CACHE = CacheEnvironment(environment={}, home=None)
type PublishedAnswer = str | cabc.Callable[[PublicApiInvocation, CacheEnvironment], str]


def invocation(
    root: Path,
    package: str = "rstest-bdd",
    published_version: str = "0.6.0",
) -> PublicApiInvocation:
    """Build an invocation rooted at *root* for one package.

    Parameters
    ----------
    root : Path
        The temporary repository root.
    package : str, default="rstest-bdd"
        The package whose surface the invocation checks.
    published_version : str, default="0.6.0"
        The published baseline recorded in the configuration.

    Returns
    -------
    PublicApiInvocation
        An invocation configured for the temporary test seams.
    """
    return PublicApiInvocation(
        root=root,
        cargo="cargo",
        toolchain="n",
        configuration=GateConfiguration(
            package=package, published_version=published_version
        ),
        environment={},
    )


def record(root: Path, text: str) -> Path:
    """Write a recording and return its path.

    Parameters
    ----------
    root : Path
        The directory that will hold the recording.
    text : str
        The recording contents to write.

    Returns
    -------
    Path
        The written recording path.
    """
    path = root / "surface.api"
    path.write_text(text, encoding="utf-8")
    return path


@dataclasses.dataclass(slots=True)
class SeamCalls:
    """The values the replaced subprocess seams received.

    Attributes
    ----------
    generated : list[PublicApiInvocation]
        Invocations passed to the replaced listing seam.
    published : list[tuple[PublicApiInvocation, CacheEnvironment]]
        Invocations and cache environments passed to the published-diff seam.
    versions : list[tuple[PublicApiInvocation, str]]
        Invocations and expected versions passed to the tool-version seam.
    """

    generated: list[PublicApiInvocation] = dataclasses.field(default_factory=list)
    published: list[tuple[PublicApiInvocation, CacheEnvironment]] = dataclasses.field(
        default_factory=list
    )
    versions: list[tuple[PublicApiInvocation, str]] = dataclasses.field(
        default_factory=list
    )


@contextlib.contextmanager
def stub(
    *,
    generated: str = LISTING,
    published: PublishedAnswer = DIFF_CLEAN,
) -> cabc.Generator[SeamCalls]:
    """Replace the input seams and record what they receive.

    A callable *published* is called as-is, so a seam that raises the
    registry error keeps raising it.

    Parameters
    ----------
    generated : str, default=LISTING
        The surface returned by the replaced listing seam.
    published : PublishedAnswer, default=DIFF_CLEAN
        The diff output or callable answering the published-diff seam.

    Yields
    ------
    SeamCalls
        The invocations and arguments the seams receive during the block.
    """
    calls = SeamCalls()

    def check_version(candidate: PublicApiInvocation, expected: str) -> None:
        """Record the tool-version query."""
        calls.versions.append((candidate, expected))

    def list_current(candidate: PublicApiInvocation) -> str:
        """Record the listing request and return the canned listing."""
        calls.generated.append(candidate)
        return generated

    def diff(
        candidate: PublicApiInvocation,
        cache: CacheEnvironment,
    ) -> str:
        """Record the published diff request and answer it."""
        calls.published.append((candidate, cache))
        if isinstance(published, str):
            return published
        return published(candidate, cache)

    with (
        mock.patch.object(inputs, "run_version_query", new=check_version),
        mock.patch.object(inputs, "run_listing", new=list_current),
        mock.patch.object(inputs, "run_published_diff", new=diff),
    ):
        yield calls


def check(
    recorded: Path,
    *,
    generated: str = LISTING,
    published: PublishedAnswer = DIFF_CLEAN,
) -> GateOutcome:
    """Run one check-mode gate with the input seams replaced.

    Parameters
    ----------
    recorded : Path
        The recording to compare against.
    generated : str, default=LISTING
        The surface returned by the replaced listing seam.
    published : PublishedAnswer, default=DIFF_CLEAN
        The diff output or callable answering the published-diff seam.

    Returns
    -------
    GateOutcome
        The structured outcome the gate produced.
    """
    with stub(generated=generated, published=published):
        return gate.acquire_and_decide_surface(
            invocation(recorded.parent),
            recorded,
            tool_version="0",
            cache=CACHE,
        )
