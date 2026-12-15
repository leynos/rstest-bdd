"""A temporary repository root and a POSIX `cargo` stand-in.

The recorded public-API gate is exercised as a process, so every test needs a
repository root, a recording, and a `cargo` executable that reports the
argument vector and environment it received. Both test modules share this
support module so neither owns the stand-in's shape.

``build_gate`` returns a fresh :class:`Gate` under pytest's ``tmp_path``;
tests reach it through the ``gate`` fixture that each module declares.
"""

import dataclasses
import os
import stat
import subprocess  # ruff: ignore[suspicious-subprocess-import] - invokes a fixed test-controlled stand-in.
import sys
import typing as typ
from pathlib import Path

if typ.TYPE_CHECKING:
    import collections.abc as cabc

REPOSITORY_ROOT = Path(__file__).resolve().parents[2]
GATE_SCRIPT = REPOSITORY_ROOT / "scripts" / "check_public_api.py"
RECORDED = Path("tools") / "public-api" / "rstest-bdd.api"
HARNESS_RECORDED = Path("tools") / "public-api" / "rstest-bdd-harness.api"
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

FAKE_CARGO = """\
#!/usr/bin/env sh
printf '%s\\n' "$*" >> "$FAKE_CARGO_LOG"
printf 'CARGO_NET_OFFLINE=%s\\n' "${CARGO_NET_OFFLINE:-unset}" >> "$FAKE_ENV_LOG"
mode=listing
package=
while [ "$#" -gt 0 ]; do
    case "$1" in
        --version) mode=version ;;
        diff) mode=diff ;;
        -p) shift; package="$1" ;;
    esac
    shift
done
# Each package gets its own listing file, so a gate that generated the wrong
# package's surface would read a different file and fail.
if [ -n "$package" ] && [ -f "$FAKE_LISTING_FILE.$package" ]; then
    listing="$FAKE_LISTING_FILE.$package"
else
    listing="$FAKE_LISTING_FILE"
fi
case "$mode" in
    version)
        printf '%s\\n' "${FAKE_VERSION_OUTPUT:-cargo-public-api 0.53.0}"
        exit "${FAKE_VERSION_STATUS:-0}"
        ;;
    diff)
        cat "$FAKE_DIFF_FILE"
        printf '%s' "${FAKE_DIFF_STDERR:-}" >&2
        exit "${FAKE_DIFF_STATUS:-0}"
        ;;
    *)
        cat "$listing"
        printf '%s' "${FAKE_LISTING_STDERR:-}" >&2
        exit "${FAKE_LISTING_STATUS:-0}"
        ;;
esac
"""


@dataclasses.dataclass(frozen=True, slots=True)
class Gate:
    """A temporary repository root and the stand-in it drives."""

    root: Path
    fake_cargo: Path
    listing: Path
    published: Path
    cargo_log: Path
    environment_log: Path

    def run(
        self,
        *arguments: str,
        overrides: cabc.Mapping[str, str] | None = None,
    ) -> subprocess.CompletedProcess[str]:
        """
        Run the gate against this root.

        Parameters
        ----------
        *arguments : str
            Extra command-line arguments for the gate.
        overrides : collections.abc.Mapping[str, str] | None
            Extra child-environment settings, such as a stand-in failure
            status. They never touch the pytest process environment.

        Returns
        -------
        subprocess.CompletedProcess[str]
            The completed gate process.
        """
        return self.run_with_cargo(self.fake_cargo, *arguments, overrides=overrides)

    def run_with_cargo(
        self,
        cargo: Path,
        *arguments: str,
        overrides: cabc.Mapping[str, str] | None = None,
    ) -> subprocess.CompletedProcess[str]:
        """
        Run the gate with *cargo* in place of the stand-in.

        Parameters
        ----------
        cargo : Path
            The executable to pass as ``--cargo``.
        *arguments : str
            Extra command-line arguments for the gate.
        overrides : collections.abc.Mapping[str, str] | None
            Extra child-environment settings.

        Returns
        -------
        subprocess.CompletedProcess[str]
            The completed gate process.
        """
        environment = os.environ.copy()
        environment["FAKE_CARGO_LOG"] = str(self.cargo_log)
        environment["FAKE_ENV_LOG"] = str(self.environment_log)
        environment["FAKE_LISTING_FILE"] = str(self.listing)
        environment["FAKE_DIFF_FILE"] = str(self.published)
        # The parent's offline setting, if any, must not reach the gate: the
        # gate sets it for its own children. A caller can also force one in
        # through `overrides` to prove the gate overrides rather than defers.
        environment.pop("CARGO_NET_OFFLINE", None)
        if overrides is not None:
            environment.update(overrides)
        return subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - the test controls the executable and arguments.
            [
                sys.executable,
                str(GATE_SCRIPT),
                "--root",
                str(self.root),
                "--cargo",
                str(cargo),
                "--tool-version",
                "0.53.0",
                *arguments,
            ],
            cwd=REPOSITORY_ROOT,
            env=environment,
            text=True,
            capture_output=True,
            check=False,
        )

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
        The temporary repository root and the stand-in it drives.
    """
    root = tmp_path / "repository"
    (root / CONFIGURATION.parent).mkdir(parents=True)
    packages = {
        "gate.toml": "rstest-bdd",
        "harness.toml": "rstest-bdd-harness",
        "patterns.toml": "rstest-bdd-patterns",
    }
    for name, package in packages.items():
        (root / CONFIGURATION.parent / name).write_text(
            f'package = "{package}"\npublished-version = "0.6.0"\n',
            encoding="utf-8",
        )
    # The harness gets its own item, so a gate that generated the facade
    # surface for the harness would compare against the wrong recording.
    (root / RECORDED).write_text(LISTING, encoding="utf-8")
    (root / HARNESS_RECORDED).write_text(HARNESS_LISTING, encoding="utf-8")
    (root / "tools/public-api/rstest-bdd-patterns.api").write_text(
        PATTERNS_LISTING, encoding="utf-8"
    )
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
    fake_cargo = tmp_path / "fake-cargo"
    fake_cargo.write_text(FAKE_CARGO, encoding="utf-8")
    fake_cargo.chmod(fake_cargo.stat().st_mode | stat.S_IXUSR)
    cargo_log = tmp_path / "cargo.log"
    environment_log = tmp_path / "environment.log"
    cargo_log.touch()
    environment_log.touch()
    return Gate(
        root=root,
        fake_cargo=fake_cargo,
        listing=listing,
        published=published,
        cargo_log=cargo_log,
        environment_log=environment_log,
    )
