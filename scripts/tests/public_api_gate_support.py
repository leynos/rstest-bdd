"""An in-process driver for the recorded public-API gate.

The gate is a script, but almost every behaviour it owns — the exit status for
each failure, the messages, the recording it writes, and the environment it
gives its children — is decided by Python it calls directly. Driving the script
through ``main`` in this process with the one subprocess seam replaced exercises
all of that on every platform.

The seam is ``public_api_commands.run_bounded``: :class:`FakeCargo` answers
it the way a ``cargo public-api`` binary would, recording each argv and the
``CARGO_NET_OFFLINE`` value it received, and reproducing a failure status or a
start failure on request.

The same fake, written out as a program, is what
``test_check_public_api_process`` runs as a real child. It is Python rather
than a shell script so that child runs on every platform: the launcher is a
``.cmd`` file on Windows and a ``sh`` script elsewhere, and both hand the same
program to this interpreter. :func:`public_api_cargo_stand_in.write_cargo_stand_in`
is the single definition of that pair.
"""

import contextlib
import dataclasses
import io
import subprocess  # ruff: ignore[suspicious-subprocess-import] - replaced by a fake; no command runs.
import typing as typ
from pathlib import Path
from unittest import mock

import check_public_api
import public_api_commands
import pytest

if typ.TYPE_CHECKING:
    import collections.abc as cabc

REPOSITORY_ROOT = Path(__file__).resolve().parents[2]
RECORDED = Path("tools") / "public-api" / "rstest-bdd.api"
HARNESS_RECORDED = Path("tools") / "public-api" / "rstest-bdd-harness.api"
PATTERNS_RECORDED = Path("tools") / "public-api" / "rstest-bdd-patterns.api"
CONFIGURATION = Path("tools") / "public-api" / "gate.toml"
LISTING = "pub fn rstest_bdd::first\npub struct rstest_bdd::Second\n"
HARNESS_LISTING = "pub struct rstest_bdd_harness::HarnessError\n"
PATTERNS_LISTING = "pub enum rstest_bdd_patterns::StepKeyword\n"
PUBLISHED_DIFF = """\
Removed items from the public API
=================================
(none)

Changed items in the public API
===============================
(none)

Added items to the public API
=============================
+pub struct rstest_bdd::prelude::Slot
"""
PACKAGES = {
    "gate.toml": "rstest-bdd",
    "harness.toml": "rstest-bdd-harness",
    "patterns.toml": "rstest-bdd-patterns",
}


@dataclasses.dataclass(frozen=True, slots=True)
class Result:
    """What a gate run reported, shaped like a completed process."""

    returncode: int
    stdout: str
    stderr: str


@dataclasses.dataclass(frozen=True, slots=True)
class FakeCargo:
    """A `cargo public-api` stand-in at the subprocess boundary.

    Attributes
    ----------
    listing : Path
        The file holding the ``rstest-bdd`` surface.
    published : Path
        The file holding the published diff.
    cargo_log : Path
        Receives one line per invocation.
    environment_log : Path
        Receives the ``CARGO_NET_OFFLINE`` value seen per invocation.
    overrides : collections.abc.Mapping[str, str]
        Stand-in settings, mirroring the shell stand-in's ``FAKE_*`` variables.
    """

    listing: Path
    published: Path
    cargo_log: Path
    environment_log: Path
    overrides: cabc.Mapping[str, str]

    def __call__(
        self,
        argv: cabc.Sequence[str],
        *,
        cwd: object = None,
        env: cabc.Mapping[str, str] | None = None,
        timeout: object = None,
    ) -> subprocess.CompletedProcess[str]:
        """Answer one fixed-argv Cargo invocation at the bounded-run seam."""
        argument_vector = tuple(argv)
        self._append(self.cargo_log, " ".join(argument_vector))
        offline = (env or {}).get("CARGO_NET_OFFLINE", "unset")
        self._append(self.environment_log, f"CARGO_NET_OFFLINE={offline}")
        if self.overrides.get("FAKE_START_FAILURE") == "1":
            message = "could not start the command"
            raise FileNotFoundError(message)
        if self.overrides.get("FAKE_TIMEOUT") == "1":
            seconds = timeout if isinstance(timeout, float) else 0.0
            raise subprocess.TimeoutExpired(list(argument_vector), seconds)
        mode, package = self._parse(argument_vector)
        if mode == "version":
            return self._completed(
                argument_vector,
                self.overrides.get("FAKE_VERSION_OUTPUT", "cargo-public-api 0.53.0"),
                "",
                self.overrides.get("FAKE_VERSION_STATUS", "0"),
            )
        if mode == "diff":
            return self._completed(
                argument_vector,
                self.published.read_text(encoding="utf-8"),
                self.overrides.get("FAKE_DIFF_STDERR", ""),
                self.overrides.get("FAKE_DIFF_STATUS", "0"),
            )
        return self._completed(
            argument_vector,
            self._listing(package).read_text(encoding="utf-8"),
            self.overrides.get("FAKE_LISTING_STDERR", ""),
            self.overrides.get("FAKE_LISTING_STATUS", "0"),
        )

    def _listing(self, package: str) -> Path:
        """Return the per-package listing, or the facade listing when absent."""
        candidate = self.listing.with_name(f"{self.listing.name}.{package}")
        return candidate if package and candidate.is_file() else self.listing

    @staticmethod
    def _parse(argv: cabc.Sequence[str]) -> tuple[str, str]:
        """Return the mode and package an argv selects."""
        mode = "listing"
        package = ""
        remaining = list(argv)
        while remaining:
            argument = remaining.pop(0)
            if argument == "--version":
                mode = "version"
            elif argument == "diff":
                mode = "diff"
            elif argument == "-p" and remaining:
                package = remaining.pop(0)
        return mode, package

    @staticmethod
    def _completed(
        argv: cabc.Sequence[str], stdout: str, stderr: str, status: str
    ) -> subprocess.CompletedProcess[str]:
        """Return a completed process carrying *stdout* and *stderr*."""
        return subprocess.CompletedProcess(
            args=tuple(argv), returncode=int(status), stdout=stdout, stderr=stderr
        )

    @staticmethod
    def _append(path: Path, line: str) -> None:
        """Append one line to *path*."""
        with path.open("a", encoding="utf-8") as handle:
            handle.write(f"{line}\n")


@dataclasses.dataclass(frozen=True, slots=True)
class Gate:
    """A temporary repository root and the fake it drives."""

    root: Path
    listing: Path
    published: Path
    cargo_log: Path
    environment_log: Path

    def run(
        self,
        *arguments: str,
        overrides: cabc.Mapping[str, str] | None = None,
    ) -> Result:
        """
        Run the gate against this root in this process.

        Parameters
        ----------
        *arguments : str
            Extra command-line arguments; ``--update`` selects record mode.
        overrides : collections.abc.Mapping[str, str] | None
            Stand-in settings, such as a failure status.

        Returns
        -------
        Result
            The status the script would exit with, and what it printed.
        """
        fake = FakeCargo(
            listing=self.listing,
            published=self.published,
            cargo_log=self.cargo_log,
            environment_log=self.environment_log,
            overrides=overrides or {},
        )
        options = check_public_api.GateOptions(
            tool_version="0.53.0",
            root=self.root,
            config=None,
            cargo="cargo",
            toolchain="nightly-test",
            update="--update" in arguments,
        )
        return self._invoke(options, fake)

    def run_with_cargo(self, cargo: Path, *arguments: str) -> Result:
        """
        Run the gate with *cargo* as the executable, which cannot start.

        Parameters
        ----------
        cargo : Path
            A path that does not exist, to exercise the start failure.
        *arguments : str
            Extra command-line arguments.

        Returns
        -------
        Result
            The status the script would exit with, and what it printed.
        """
        fake = FakeCargo(
            listing=self.listing,
            published=self.published,
            cargo_log=self.cargo_log,
            environment_log=self.environment_log,
            overrides={"FAKE_START_FAILURE": "1"},
        )
        options = check_public_api.GateOptions(
            tool_version="0.53.0",
            root=self.root,
            cargo=str(cargo),
            toolchain="nightly-test",
            update="--update" in arguments,
        )
        return self._invoke(options, fake)

    @staticmethod
    def _invoke(options: check_public_api.GateOptions, fake: FakeCargo) -> Result:
        """Run `main` with the subprocess seam replaced by *fake*."""
        out, err = io.StringIO(), io.StringIO()
        with (
            mock.patch.object(public_api_commands, "run_bounded", fake),
            contextlib.redirect_stdout(out),
            contextlib.redirect_stderr(err),
        ):
            status = check_public_api.main(options)
        return Result(returncode=status, stdout=out.getvalue(), stderr=err.getvalue())

    def invocations(self) -> list[str]:
        """
        Return one line per stand-in invocation.

        Returns
        -------
        list[str]
            The recorded argument vectors, in call order.
        """
        return self.cargo_log.read_text(encoding="utf-8").splitlines()

    def child_environments(self) -> list[str]:
        """
        Return the network value each invocation received.

        Returns
        -------
        list[str]
            The ``CARGO_NET_OFFLINE`` line recorded per invocation.
        """
        return self.environment_log.read_text(encoding="utf-8").splitlines()


def build_gate(tmp_path: Path) -> Gate:
    """Create an isolated repository root with agreeing recordings.

    Both configured surfaces are written so the default multi-configuration
    run has an agreeing recording for each; a test that checks one surface
    edits or removes only that one.

    Parameters
    ----------
    tmp_path : Path
        pytest's per-test temporary directory.

    Returns
    -------
    Gate
        The temporary repository root and the fake it drives.
    """
    root = tmp_path / "repository"
    (root / CONFIGURATION.parent).mkdir(parents=True)
    for name, package in PACKAGES.items():
        (root / CONFIGURATION.parent / name).write_text(
            f'package = "{package}"\npublished-version = "0.6.0"\n',
            encoding="utf-8",
        )
    # The harness and patterns get their own items, so a gate that generated
    # the facade surface for either would compare against the wrong recording.
    (root / RECORDED).write_text(LISTING, encoding="utf-8")
    (root / HARNESS_RECORDED).write_text(HARNESS_LISTING, encoding="utf-8")
    (root / PATTERNS_RECORDED).write_text(PATTERNS_LISTING, encoding="utf-8")
    listing = tmp_path / "listing.txt"
    listing.write_text(LISTING, encoding="utf-8")
    (tmp_path / "listing.txt.rstest-bdd-harness").write_text(
        HARNESS_LISTING, encoding="utf-8"
    )
    (tmp_path / "listing.txt.rstest-bdd-patterns").write_text(
        PATTERNS_LISTING, encoding="utf-8"
    )
    published = tmp_path / "published-diff.txt"
    published.write_text(PUBLISHED_DIFF, encoding="utf-8")
    cargo_log = tmp_path / "cargo.log"
    environment_log = tmp_path / "environment.log"
    cargo_log.touch()
    environment_log.touch()
    return Gate(
        root=root,
        listing=listing,
        published=published,
        cargo_log=cargo_log,
        environment_log=environment_log,
    )


def symlink_loop(tmp_path: Path) -> Path:
    """Return a self-referential symlink under *tmp_path*, or skip if unsupported.

    Parameters
    ----------
    tmp_path : Path
        The directory in which to create the loop.

    Returns
    -------
    Path
        The symlink loop path.
    """
    loop = tmp_path / "cache-loop"
    try:
        loop.symlink_to(loop, target_is_directory=True)
    except (OSError, NotImplementedError) as error:
        pytest.skip(f"this platform cannot create symlink loops: {error}")
    return loop
