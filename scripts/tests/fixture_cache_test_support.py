"""Shared stand-ins for the fixture package-cache receipt tests.

The receipt tests and the command-mode tests both need a recording Cargo
runner, a deterministic clock, and the one helper that wires them into a
:class:`~validate_fixture_cache.ValidationContext`. Keeping those here rather
than in either test module means a change to the context's shape is made once,
and neither test module outgrows the 400-line budget.
"""

import subprocess  # ruff: ignore[suspicious-subprocess-import] - tests build stand-in CompletedProcess values.
import typing as typ

from fixture_cache_receipt import (
    INVOCATION_TAG_ENV_VAR,
    CacheEnvironment,
    CacheReceipt,
    cache_environment,
    expected_receipt,
)
from fixture_lockfile_cargo import cargo_offline_fetch_command
from fixture_lockfile_reporting import FixtureLockfileError
from validate_fixture_cache import ValidationContext

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

    from fixture_cache_reporting import Runner


class RecordingRunner:
    """A stand-in for the locked, offline fixture fetch.

    Records every manifest it is asked to fetch and answers with a synthetic
    completed invocation, so a test can assert both that Cargo was (or was
    not) launched and what the caller did with a failure.
    """

    def __init__(
        self,
        failing: frozenset[Path] = frozenset(),
        *,
        unstartable: bool = False,
    ) -> None:
        """Configure the runner's failures."""
        self.calls: list[Path] = []
        self.failing = failing
        self.unstartable = unstartable

    def __call__(self, manifest: Path) -> subprocess.CompletedProcess[str]:
        """Record *manifest* and answer with a synthetic fetch outcome."""
        self.calls.append(manifest)
        if self.unstartable:
            raise FixtureLockfileError(
                FixtureLockfileError.cargo_unavailable_message(
                    "cargo", manifest, OSError("not started")
                )
            )
        return subprocess.CompletedProcess(
            args=cargo_offline_fetch_command(manifest),
            returncode=1 if manifest in self.failing else 0,
            stdout="",
            stderr="error: failed to download a locked package\n"
            if manifest in self.failing
            else "",
        )


class SteppingClock:
    """A deterministic monotonic clock that advances by a fixed step."""

    def __init__(self, step: float = 0.25) -> None:
        """Start at zero and advance by *step* on each read."""
        self.step = step
        self.now = 0.0

    def __call__(self) -> float:
        """Return the current reading and advance the clock."""
        reading = self.now
        self.now += self.step
        return reading


#: The token the Makefile supplies to one invocation.
TEST_TAG = "test-invocation-token"


def context_for(
    root: Path,
    env: cabc.Mapping[str, str],
    runner: Runner,
    clock: SteppingClock | None = None,
) -> ValidationContext:
    """Return a validation context wired to the test's effects."""
    environment = dict(env)
    environment.setdefault(INVOCATION_TAG_ENV_VAR, TEST_TAG)
    return ValidationContext(root, environment, runner, clock or SteppingClock())


def receipt_for(root: Path, cargo_home: str) -> CacheReceipt:
    """Return the evidence a clean validation would record for *root*."""
    return expected_receipt(
        root, {"CARGO_HOME": cargo_home, INVOCATION_TAG_ENV_VAR: TEST_TAG}
    )


def environment_for(root: Path, cargo_home: str) -> CacheEnvironment:
    """Return the per-command evidence for the synthetic repository."""
    return cache_environment(
        root, {"CARGO_HOME": cargo_home, INVOCATION_TAG_ENV_VAR: TEST_TAG}
    )
