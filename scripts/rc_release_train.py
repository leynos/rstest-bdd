#!/usr/bin/env python3
"""Qualify the v0.7.0 release train at its declared Rust floors.

This is the operator entry point for the release gate described by the
ExecPlan and ``docs/releasing-crates.md``. It keeps the steps separate:
``inspect`` checks retained archives against ``lading.toml``; ``qualify`` runs
the fresh resolver-2 consumer matrix at the 1.88 and 1.89 floors and writes a
digest-bound report; ``admit`` re-checks a report before upload; ``publish``
uploads only an admitted candidate in release order; and
``verify-registry`` repeats representative checks against crates.io.

Run ``uv run python scripts/rc_release_train.py <command> --help`` for the
options of each command.
"""

import dataclasses as dc
import os
import sys
import typing as typ
from pathlib import Path

import cyclopts
from cyclopts import Parameter
from cyclopts.exceptions import CycloptsError
from release_admit import AdmissionExpectations, admit_report_file
from release_cases import required_cases, select_cases
from release_command import ReleaseGateError
from release_inventory import inspect_package_dir
from release_report import (
    QualificationReport,
    ReportHeader,
    build_report,
    source_revision,
    write_report,
)
from release_run_context import CaseContext
from release_runner import (
    check_gpui_prerequisites,
    host_target,
    toolchain_versions,
)

if typ.TYPE_CHECKING:
    import collections.abc as cabc

    from release_cases import Case
    from release_inventory import CandidateSet
    from release_result import CaseExecution

REPOSITORY_ROOT = Path(__file__).resolve().parents[1]
DEFAULT_CANDIDATE_DIR = REPOSITORY_ROOT / "target" / "release-candidate"


def default_scratch() -> Path:
    """Return the default consumer scratch directory, outside the checkout.

    The directory lives under the user cache so Cargo does not read the
    checkout's ``.cargo/config.toml`` (nightly-only flags) for stable floor
    toolchains.

    Returns
    -------
    Path
        ``$XDG_CACHE_HOME/rstest-bdd-release-qualification`` or the
        equivalent under ``$HOME/.cache``.
    """
    base = Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache")
    return base / "rstest-bdd-release-qualification"


DEFAULT_SCRATCH_DIR = default_scratch()
#: Cargo target directory packaging writes ``package/`` archives into.
CONTAINING_PACKAGE_TARGET = "release-package-target"
#: Commands whose workflow hand-off is documented in the release guide.
PUBLISH_SUBCOMMANDS = ("inspect", "qualify", "admit", "publish", "verify-registry")


@dc.dataclass(frozen=True, slots=True)
class Options:
    """Shared options for the release gate commands.

    Attributes
    ----------
    root:
        Repository root.
    candidate_dir:
        Directory of retained candidate archives.
    report:
        Qualification report path.
    scratch:
        Scratch directory for consumer workspaces.
    cases:
        Case names to run; empty for the full matrix.
    graph_only:
        Stop each case after its graph verdict, without compiling the canary.
    """

    root: Path = REPOSITORY_ROOT
    candidate_dir: Path = DEFAULT_CANDIDATE_DIR
    report: Path = DEFAULT_CANDIDATE_DIR / "report.json"
    scratch: Path = DEFAULT_SCRATCH_DIR
    cases: tuple[str, ...] = ()
    graph_only: bool = False


@dc.dataclass(frozen=True, slots=True)
class _CliOptions:
    """The command-line surface, flattened by Cyclopts."""

    root: typ.Annotated[Path, Parameter(help="Repository root")] = REPOSITORY_ROOT
    candidate_dir: typ.Annotated[
        Path, Parameter(help="Directory of retained candidate archives")
    ] = DEFAULT_CANDIDATE_DIR
    report: typ.Annotated[Path, Parameter(help="Qualification report path")] = (
        DEFAULT_CANDIDATE_DIR / "report.json"
    )
    scratch: typ.Annotated[
        Path, Parameter(help="Scratch directory for consumer workspaces")
    ] = DEFAULT_SCRATCH_DIR
    case: typ.Annotated[
        list[str] | None, Parameter(help="Cases to run; default is all")
    ] = None
    graph_only: typ.Annotated[
        bool, Parameter(help="Stop after each graph verdict; do not compile")
    ] = False

    def to_options(self) -> Options:
        """Return the gate options this command line names."""
        return Options(
            root=self.root,
            candidate_dir=self.candidate_dir,
            report=self.report,
            scratch=self.scratch,
            cases=tuple(self.case or ()),
            graph_only=self.graph_only,
        )


def _retain(options: Options) -> CandidateSet:
    """Package the release train and retain it in the candidate directory.

    Returns
    -------
    CandidateSet
        The inspected candidate archives in release order.
    """
    from release_inventory import lading_order
    from release_stage import (
        ensure_clean_tree,
        package_train,
        retain_candidate,
        source_revision,
    )

    ensure_clean_tree(options.root)
    packages = lading_order(options.root)
    targets = {name: options.root / "crates" / name for name in packages}
    target_dir = options.root / "target" / CONTAINING_PACKAGE_TARGET
    archives = package_train(
        options.root,
        targets,
        target_dir=target_dir,
        packages=packages,
    )
    return retain_candidate(
        options.root,
        archives,
        options.candidate_dir,
        source_revision=source_revision(options.root),
    )


def _inspect(options: Options) -> int:
    """Inspect candidate archives and print a summary."""
    try:
        candidate = inspect_package_dir(options.root, options.candidate_dir)
    except ReleaseGateError as error:
        print(str(error), file=sys.stderr)
        return 1
    for archive in candidate.archives:
        print(
            f"{archive.name} {archive.version} rust-version={archive.rust_version} "
            f"sha256={archive.sha256}"
        )
    return 0


def _run_case(context: CaseContext) -> CaseExecution:
    """Run one matrix case, dispatching the CLI case to its own runner."""
    from release_cli import run_cli_case
    from release_runner import run_library_case

    runner = run_cli_case if context.case.name == "cli-binary" else run_library_case
    execution = runner(context)
    case = context.case
    status = execution.verdict.status
    print(f"{case.name}: {status} ({execution.verdict.stage or 'ok'})")
    if status != "pass":
        print(f"  {execution.verdict.message}", file=sys.stderr)
    return execution


def _qualify(
    options: Options, inherited: cabc.Mapping[str, str]
) -> tuple[QualificationReport, tuple[Case, ...]]:
    """Run the matrix and return the report with its cases."""
    from release_repository import commit_candidate_repository
    from release_stage import read_stamp, worktree_is_clean

    revision = source_revision(options.root)
    stale_stamp = read_stamp(options.candidate_dir) != revision
    reusable = read_stamp(options.candidate_dir) == revision
    if reusable and worktree_is_clean(options.root):
        reusable = bool(sorted(options.candidate_dir.glob("*.crate")))
    if reusable and not stale_stamp:
        candidate = inspect_package_dir(options.root, options.candidate_dir)
    else:
        candidate = _retain(options)
    cases = select_cases(list(options.cases))
    build = not options.graph_only
    target = host_target()
    check_gpui_prerequisites(cases, build=build)
    options.scratch.mkdir(parents=True, exist_ok=True)
    repository = commit_candidate_repository(
        candidate.by_name, options.scratch / "candidates"
    )
    executions: dict[str, CaseExecution] = {}
    for case in cases:
        executions[case.name] = _run_case(
            CaseContext(
                case=case,
                candidate=candidate,
                scratch=options.scratch,
                inherited=inherited,
                repository=repository,
                target=target,
                build=build,
            )
        )
    report = build_report(
        candidate,
        executions,
        ReportHeader(
            revision=source_revision(options.root),
            target=target,
            rustc_versions=toolchain_versions(cases),
        ),
    )
    return report, cases


def run_qualification(
    options: Options,
    *,
    inherited: cabc.Mapping[str, str] | None = None,
) -> int:
    """Run the fresh consumer matrix and write the qualification report."""
    environment = dict(inherited) if inherited is not None else dict(os.environ)
    try:
        report, _ = _qualify(options, environment)
        write_report(options.report, report)
    except ReleaseGateError as error:
        print(str(error), file=sys.stderr)
        return 1
    print(f"report: {options.report}")
    return 0 if report.passed else 1


def _check_provenance(candidate: CandidateSet, options: Options) -> None:
    """Refuse a candidate whose stamp is absent or names another revision."""
    revision = source_revision(options.root)
    if candidate.source_revision != revision:
        message = (
            f"candidate archives were packaged from "
            f"{candidate.source_revision!r}, not the current revision "
            f"{revision!r}; re-run qualify to package a fresh candidate"
        )
        raise ReleaseGateError(message)


def _admit(options: Options) -> int:
    """Check the report against the candidate archives and the host."""
    try:
        candidate = inspect_package_dir(options.root, options.candidate_dir)
        _check_provenance(candidate, options)
        admission = admit_report_file(
            options.report,
            candidate,
            AdmissionExpectations(
                expected_revision=source_revision(options.root),
                expected_target=host_target(),
                toolchains=toolchain_versions(required_cases()),
            ),
        )
        admission.require()
    except ReleaseGateError as error:
        print(str(error), file=sys.stderr)
        return 1
    print("candidate admitted for upload")
    return 0


def _publish_token() -> str | None:
    """Return the crates.io token, only ever read after admission."""
    return os.environ.get("CARGO_REGISTRY_TOKEN") or os.environ.get("CRATES_IO_TOKEN")


def _publish(options: Options) -> int:
    """Admit the candidate and upload its archives in release order."""
    from release_admission_gate import AdmissionContext, admit_candidate
    from release_publish import Publisher, publish_archives

    try:
        candidate = inspect_package_dir(options.root, options.candidate_dir)
        _check_provenance(candidate, options)
        admission = admit_candidate(
            candidate,
            AdmissionContext(
                report_path=options.report,
                revision=source_revision(options.root),
                target=host_target(),
                toolchains=toolchain_versions(required_cases()),
            ),
        )
        admission.require()
    except ReleaseGateError as error:
        print(str(error), file=sys.stderr)
        return 1
    token = _publish_token()
    if token is None:
        print(
            "no crates.io token (CARGO_REGISTRY_TOKEN or CRATES_IO_TOKEN)",
            file=sys.stderr,
        )
        return 1
    try:
        results = publish_archives(candidate, Publisher(token=token))
    except ReleaseGateError as error:
        print(str(error), file=sys.stderr)
        return 1
    for name, action in results:
        print(f"{name}: {action}")
    return 0


def _run_cli(argv: cabc.Sequence[str] | None = None) -> int:
    """Build the Cyclopts application and run it."""
    app: cyclopts.App = cyclopts.App(
        name="rc-release-train",
        help="Qualify the v0.7.0 release train at its declared Rust floors.",
        exit_on_error=False,
    )

    @app.command(name="inspect")
    def inspect_command(
        options: typ.Annotated[_CliOptions, Parameter(name="*")] | None = None,
    ) -> int:
        """Inspect the candidate archives against the release train."""
        return _inspect((options or _CliOptions()).to_options())

    @app.command(name="qualify")
    def qualify_command(
        options: typ.Annotated[_CliOptions, Parameter(name="*")] | None = None,
    ) -> int:
        """Run the fresh consumer matrix and write the report."""
        return run_qualification((options or _CliOptions()).to_options())

    @app.command(name="admit")
    def admit_command(
        options: typ.Annotated[_CliOptions, Parameter(name="*")] | None = None,
    ) -> int:
        """Admit or refuse the candidate using its qualification report."""
        return _admit((options or _CliOptions()).to_options())

    @app.command(name="publish")
    def publish_command(
        options: typ.Annotated[_CliOptions, Parameter(name="*")] | None = None,
    ) -> int:
        """Admit the candidate and upload its archives in release order."""
        return _publish((options or _CliOptions()).to_options())

    @app.command(name="verify-registry")
    def verify_registry_command(
        options: typ.Annotated[_CliOptions, Parameter(name="*")] | None = None,
    ) -> int:
        """Verify the published crates at their floors from crates.io."""
        from release_verify_registry import verify_registry

        resolved = options or _CliOptions()
        return verify_registry(resolved.report, resolved.scratch)

    try:
        return int(app(argv))
    except CycloptsError as error:
        print(error, file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(_run_cli())
