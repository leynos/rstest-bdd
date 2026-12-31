"""Run one step of the variant-admission cold-path validation, and bound it.

The driver in ``check_variant_admission_workflow`` composes steps and judges
their outcomes; this module starts a command against an isolated target root,
hands it the command-boundary report path, and makes the step's bound reach
the whole process tree.

The report is a file named by ``RSTEST_BDD_VARIANT_ADMISSION_CMD_REPORT``,
not a scan of a step's output: the outer ``cargo`` or ``cargo-nextest``
compiles the test binary and prints its own ``Compiling`` lines, so only the
variant-admission binary's fixture command helper can distinguish fixture
compilation from compilation of the outer test binary. That helper writes one
line per fixture ``cargo build`` and ``cargo clean`` it runs, so a reader
counts fixture commands at the command boundary.
"""

import contextlib
import os
import subprocess  # ruff: ignore[suspicious-subprocess-import] - runs fixed argvs; no shell.
import typing as typ
from pathlib import Path

from prepared_fixture_step import (
    VARIANT_ADMISSION_LINE,
    VARIANT_ADMISSION_REPORT_ENV,
)
from prepared_fixture_tree import settle

#: The repository root, two levels above ``scripts/``.
REPO_ROOT = Path(__file__).resolve().parents[1]

#: The documented remedy the refusal must name.
REMEDY = "make prepare-nested-fixtures"

#: The focused preparation command the direct-run refusals name.
FOCUSED_REMEDY = (
    "make prepare-nested-fixtures PREPARE_FLAGS='-p rstest-bdd-harness "
    "--test variant_admission'"
)

#: The package and binary selected by the focused preparation.
PREPARE_FLAGS = "-p rstest-bdd-harness --test variant_admission"

#: The case that compiles the scratch fixtures; every other case only reads.
PREPARATION_CASE = "nested_fixture_preparation"

#: The assertion cases the direct-run selection must execute and pass.
#:
#: The nextest expression below and the plain ``cargo test`` filter are both
#: derived from this tuple, and the judgement that requires these names in the
#: runner output reads the same tuple, so the selection and its expectation
#: cannot drift apart.
ASSERTION_CASES = (
    "an_unchanged_request_reproduces_its_recorded_paths",
    "two_feature_variants_in_one_profile_admit_only_the_recorded_request",
)

#: The nextest expression selecting only the assertion cases.
#:
#: ``not test(=nested_fixture_preparation)`` is spelled with the exact-name
#: operator because ``make nextest-run`` passes ``EXPR`` verbatim into a single-
#: quoted shell word without escaping: a ``$`` or an embedded quote would be
#: eaten or end that word before nextest saw the expression. The exact-name
#: operator needs neither.
ASSERTION_EXPR = (
    "binary_id(rstest-bdd-harness::variant_admission) & "
    f"not test(={PREPARATION_CASE}) & ("
    + " | ".join(f"test(={name})" for name in ASSERTION_CASES)
    + ")"
)

#: Bound each step so a hung nested build fails the gate instead of the job.
STEP_TIMEOUT_SECONDS = 1800


class CommandReport(typ.NamedTuple):
    """One line of the command-boundary report.

    Attributes
    ----------
    step : str
        Which experiment or preparation step filed the line.
    verb : str
        The ``cargo`` subcommand: ``build``, ``clean`` or ``test``.
    compiling : int
        The number of ``Compiling`` lines that command observed.
    """

    step: str
    verb: str
    compiling: int


def report_path(target_dir: Path) -> Path:
    """Return the file the variant-admission command reports are appended to.

    Parameters
    ----------
    target_dir : Path
        The isolated target root shared by every step.

    Returns
    -------
    Path
        The report path inside *target_dir*, removed with the tree.
    """
    return target_dir / "variant-admission-commands.txt"


def read_reports(target_dir: Path) -> list[CommandReport]:
    """Return the command reports recorded so far, in write order.

    Parameters
    ----------
    target_dir : Path
        The isolated target root.

    Returns
    -------
    list[CommandReport]
        Every valid line; a missing file yields an empty list.
    """
    try:
        text = report_path(target_dir).read_text(encoding="utf-8")
    except FileNotFoundError:
        return []
    reports: list[CommandReport] = []
    for line in text.splitlines():
        match = VARIANT_ADMISSION_LINE.search(line)
        if match is None:
            continue
        reports.append(
            CommandReport(
                step=match.group(1),
                verb=match.group(2),
                compiling=int(match.group(3)),
            )
        )
    return reports


def fixture_builds(reports: list[CommandReport]) -> list[CommandReport]:
    """Return the fixture ``cargo build`` invocations in *reports*.

    A ``cargo clean`` is counted separately; a ``cargo metadata`` or other
    command is not a build. Only lines written by the fixture helper appear in
    the report, so outer test-binary compilation is never included.

    Parameters
    ----------
    reports : list[CommandReport]
        The command-boundary reports recorded so far.

    Returns
    -------
    list[CommandReport]
        The build invocations among *reports*.
    """
    return [report for report in reports if report.verb == "build"]


def fixture_cleans(reports: list[CommandReport]) -> list[CommandReport]:
    """Return the fixture ``cargo clean`` invocations in *reports*.

    Parameters
    ----------
    reports : list[CommandReport]
        The command-boundary reports recorded so far.

    Returns
    -------
    list[CommandReport]
        The clean invocations among *reports*.
    """
    return [report for report in reports if report.verb == "clean"]


def preparation_argv() -> list[str]:
    """Return the focused preparation command through the Makefile.

    Returns
    -------
    list[str]
        The ``make prepare-nested-fixtures`` argv with the focused flags.
    """
    return [
        "make",
        "prepare-nested-fixtures",
        f"PREPARE_FLAGS={PREPARE_FLAGS}",
    ]


def nextest_run_argv() -> list[str]:
    """Return the filtered run half with the assertion-only expression.

    ``make nextest-run`` runs under ``profile.local``; the default profile is
    reached through the direct nextest route so it is exercised as a user
    would select it.

    Returns
    -------
    list[str]
        The ``make nextest-run`` argv selecting the assertion cases.
    """
    return [
        "make",
        "nextest-run",
        "CARGO_FLAGS=-p rstest-bdd-harness --test variant_admission",
        f"EXPR={ASSERTION_EXPR}",
    ]


def default_nextest_argv() -> list[str]:
    """Return the assertion selection under the default nextest profile.

    The build environment the Makefile's ``setup-rust`` action pins is set
    explicitly, because a bare ``cargo nextest run`` otherwise inherits the
    caller's unset ``RUSTFLAGS`` and computes a different record key than the
    Makefile's focused preparation.

    Returns
    -------
    list[str]
        The ``cargo nextest run`` argv selecting the assertion cases.
    """
    return [
        "cargo",
        "nextest",
        "run",
        "--profile",
        "default",
        "--offline",
        "-p",
        "rstest-bdd-harness",
        "--test",
        "variant_admission",
        "-E",
        ASSERTION_EXPR,
    ]


def plain_cargo_argv() -> list[str]:
    """Return the assertion selection under plain ``cargo test``.

    ``cargo test`` has no selection expression, so the cases are named as
    positional filters after a single ``--exact``. Libtest parses ``--exact``
    once, applies it to every positional filter, and rejects a second
    occurrence with ``Option 'exact' given more than once`` before running
    anything; a single flag with names from ``ASSERTION_CASES`` therefore
    selects exactly those cases and never the preparation case, which is the
    same source as ``ASSERTION_EXPR``.

    Returns
    -------
    list[str]
        The ``cargo test`` argv selecting the assertion cases.
    """
    return [
        "cargo",
        "test",
        "--locked",
        "--offline",
        "-p",
        "rstest-bdd-harness",
        "--test",
        "variant_admission",
        "--",
        "--exact",
        *ASSERTION_CASES,
    ]


def pinned_build_env() -> dict[str, str]:
    """Return the build settings the Makefile pins, for non-Make routes.

    The preparation stamp and the record key both fingerprint ``RUSTFLAGS``;
    a route that does not go through the Makefile inherits an unset value from
    an ordinary shell and would refuse the preparation the Makefile just ran.
    The value is read from the Makefile itself so overrides to ``RUST_FLAGS``
    or ``STANDARD_THREADS_FLAG`` and platforms without the mold linker are
    honoured; the Makefile owns the one definition.

    Returns
    -------
    dict[str, str]
        The environment overrides a bare Cargo route must set.

    Raises
    ------
    RuntimeError
        If the Makefile cannot be queried for its effective flags.
    """
    result = subprocess.run(
        [  # ruff: ignore[start-process-with-partial-path] - `make` is resolved from PATH like the step runners.
            "make",
            "--no-print-directory",
            "--eval",
            'print-variant-flags: ; @echo "$(RUST_FLAGS) $(STANDARD_RUSTFLAGS)"',
            "print-variant-flags",
        ],
        cwd=REPO_ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    if result.returncode != 0:
        msg = f"could not read the Makefile's effective RUSTFLAGS: {result.stderr}"
        raise RuntimeError(msg)
    flags = result.stdout.strip()
    return {"RUSTFLAGS": flags}


def run_step(
    argv: list[str],
    *,
    target_dir: Path,
    env_overrides: dict[str, str] | None = None,
) -> subprocess.CompletedProcess[str]:
    """Run one validation command against *target_dir*.

    Only ``CARGO_TARGET_DIR``, the command-boundary report path and any
    ``env_overrides`` are set. ``RUSTFLAGS`` and the other build settings stay
    the Makefile's to own for the Make-routed steps, so preparation and
    consumers cannot disagree about the environment fingerprint.

    Parameters
    ----------
    argv : list[str]
        The command and its arguments.
    target_dir : Path
        The isolated target root every step shares.
    env_overrides : dict[str, str] | None
        Extra environment values for the plain Cargo route, which must match
        the preparation's effective environment.

    Returns
    -------
    subprocess.CompletedProcess[str]
        The captured result, never raised on a non-zero status.

    Raises
    ------
    subprocess.TimeoutExpired
        When the step outlives ``STEP_TIMEOUT_SECONDS``.
    KeyboardInterrupt
        When the driver is interrupted while the step runs.
    """
    env = os.environ.copy()
    env["CARGO_TARGET_DIR"] = str(target_dir)
    env[VARIANT_ADMISSION_REPORT_ENV] = str(report_path(target_dir))
    if env_overrides:
        env.update(env_overrides)
    with contextlib.ExitStack() as stack:
        process = stack.enter_context(
            subprocess.Popen(  # ruff: ignore[subprocess-without-shell-equals-true] - fixed argv, no shell.
                argv,
                cwd=REPO_ROOT,
                env=env,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
                start_new_session=True,
            )
        )
        try:
            stdout, stderr = process.communicate(timeout=STEP_TIMEOUT_SECONDS)
        except subprocess.TimeoutExpired, KeyboardInterrupt:
            settle(stack, process)
            raise
        return subprocess.CompletedProcess(argv, process.returncode, stdout, stderr)
