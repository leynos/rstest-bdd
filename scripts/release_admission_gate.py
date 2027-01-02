"""Admit a retained candidate and publish its archives in release order.

This module combines the qualification report's admission decision with the
exact-archive publisher. Admission runs before any publisher is given a
token or any upload transport is contacted; a refused candidate never reaches
:mod:`release_publish`.
"""

import dataclasses as dc
import typing as typ

from release_admit import Admission, AdmissionExpectations, admit_report_file
from release_publish import Publisher, publish_archives

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

    from release_inventory import CandidateSet


@dc.dataclass(frozen=True, slots=True)
class AdmissionContext:
    """The publication authority a candidate is admitted against.

    Attributes
    ----------
    report_path:
        Qualification report to admit.
    revision:
        Source revision the release must come from.
    target:
        Target triple the qualification ran on.
    toolchains:
        ``rustc --version`` text keyed by floor.
    cargo_versions:
        ``cargo --version`` text keyed by floor.
    """

    report_path: Path
    revision: str
    target: str | None = None
    toolchains: cabc.Mapping[str, str] | None = None
    cargo_versions: cabc.Mapping[str, str] | None = None


def admit_candidate(candidate: CandidateSet, context: AdmissionContext) -> Admission:
    """Return the admission decision for *candidate* from *context*'s report.

    Parameters
    ----------
    candidate:
        Candidate archives freshly inspected from disk.
    context:
        Qualification report path, expected revision, target and toolchains.

    Returns
    -------
    Admission
        The admission decision; call :meth:`Admission.require` to raise.
    """
    return admit_report_file(
        context.report_path,
        candidate,
        AdmissionExpectations(
            expected_revision=context.revision,
            expected_target=context.target,
            toolchains=context.toolchains,
            cargo_versions=context.cargo_versions,
        ),
    )


def publish_candidate(
    candidate: CandidateSet,
    publisher: Publisher,
    context: AdmissionContext,
) -> list[tuple[str, str]]:
    """Admit *candidate* from *context*'s report, then publish its archives.

    Parameters
    ----------
    candidate:
        Candidate archives freshly inspected from disk.
    publisher:
        Upload configuration and transport.
    context:
        Qualification report path, expected revision, target and toolchains.

    Returns
    -------
    list[tuple[str, str]]
        One ``(name, action)`` pair per archive in release order.
    """
    admit_candidate(candidate, context).require()
    return publish_archives(candidate, publisher)
