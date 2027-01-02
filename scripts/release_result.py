"""Result records and constructors shared by the release case runners.

These records are the shape the report and admission layers consume. Keeping
them free of process code lets the runner, the CLI runner and the report
builder agree on one representation without importing each other.
"""

import dataclasses as dc
import typing as typ

if typ.TYPE_CHECKING:
    from release_consumer import Case, Mode


@dc.dataclass(frozen=True, slots=True)
class RunResult:
    """The recorded outcome of one consumer case under one mode.

    Attributes
    ----------
    case:
        Case identifier.
    mode:
        Resolver version that produced this result (``"2"`` or ``"3"``).
    policy:
        ``resolver.incompatible-rust-versions`` value.
    floor:
        Declared floor and toolchain version used.
    status:
        ``"pass"`` or ``"fail"``.
    stage:
        Failing stage (``write``, ``resolve``, ``graph``, ``build``, ``run``),
        or ``None`` on success.
    packages:
        Active dependency records for evidence.
    offenders:
        Packages whose declared floor exceeds the consumer's, with paths.
    message:
        Operator-facing failure detail when failed.
    lockfile_sha256:
        Digest of the generated ``Cargo.lock`` retained for diagnostics.
    graph:
        Complete resolved graph and its edges, when a graph was read.
    """

    case: str
    mode: str
    policy: str
    floor: str
    status: str
    stage: str | None = None
    packages: tuple[dict[str, object], ...] = ()
    offenders: tuple[dict[str, object], ...] = ()
    message: str = ""
    lockfile_sha256: str = ""
    graph: dict[str, object] | None = None

    def to_json(self) -> dict[str, object]:
        """Return a JSON-compatible record."""
        return {
            "case": self.case,
            "mode": self.mode,
            "policy": self.policy,
            "floor": self.floor,
            "status": self.status,
            "stage": self.stage,
            "packages": list(self.packages),
            "offenders": list(self.offenders),
            "message": self.message,
            "lockfile_sha256": self.lockfile_sha256,
            "graph": self.graph,
        }


@dc.dataclass(frozen=True, slots=True)
class CaseExecution:
    """Both resolver results for one case.

    Attributes
    ----------
    verdict:
        The resolver-2 ``allow`` result that decides admission.
    control:
        The resolver-3 ``fallback`` comparison; ``None`` when the floor
        compiler predates resolver 3.
    """

    verdict: RunResult
    control: RunResult | None = None


@dc.dataclass(frozen=True, slots=True)
class RunSpec:
    """The case and resolver mode a result is recorded for.

    Attributes
    ----------
    case:
        The matrix case.
    mode:
        The resolver mode that produced the result.
    """

    case: Case
    mode: Mode


@dc.dataclass(frozen=True, slots=True)
class Evidence:
    """Dependency evidence attached to a case result.

    Attributes
    ----------
    packages:
        Active dependency records.
    offenders:
        Packages whose declared floor exceeds the consumer's, with paths.
    digest:
        Digest of the generated ``Cargo.lock``.
    graph:
        Complete resolved graph and its edges, when a graph was read.
    """

    packages: tuple[dict[str, object], ...] = ()
    offenders: tuple[dict[str, object], ...] = ()
    digest: str = ""
    graph: dict[str, object] | None = None


def failed(
    spec: RunSpec,
    stage: str,
    message: str,
    evidence: Evidence | None = None,
) -> RunResult:
    """Build a failed :class:`RunResult` for *spec*.

    Parameters
    ----------
    spec:
        The case and resolver mode.
    stage:
        Failing stage name.
    message:
        Operator-facing failure detail.
    evidence:
        Dependency evidence to record.

    Returns
    -------
    RunResult
        The failed result.
    """
    case, mode = spec.case, spec.mode
    recorded = evidence or Evidence()
    return RunResult(
        case=case.name,
        mode=mode.resolver,
        policy=mode.policy,
        floor=case.floor,
        status="fail",
        stage=stage,
        packages=recorded.packages,
        offenders=recorded.offenders,
        message=message,
        lockfile_sha256=recorded.digest,
        graph=recorded.graph,
    )


def passed(
    spec: RunSpec,
    evidence: Evidence | None = None,
    *,
    stage: str | None = None,
) -> RunResult:
    """Return a passing :class:`RunResult` for *spec*.

    Parameters
    ----------
    spec:
        The case and resolver mode.
    evidence:
        Dependency evidence to record.
    stage:
        The last stage reached, such as ``"graph"`` for a graph-only pass.

    Returns
    -------
    RunResult
        The passing result.
    """
    case, mode = spec.case, spec.mode
    recorded = evidence or Evidence()
    return RunResult(
        case=case.name,
        mode=mode.resolver,
        policy=mode.policy,
        floor=case.floor,
        status="pass",
        stage=stage,
        packages=recorded.packages,
        lockfile_sha256=recorded.digest,
        graph=recorded.graph,
    )
