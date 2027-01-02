"""Guarded publication against a fake crates.io endpoint.

The publisher is exercised against a local fake HTTP endpoint that records the
exact ``PUT /api/v1/crates/new`` envelope, verifies its framing, and serves a
sparse-index file. The tests cover create, wait-for-index, resume, checksum
mismatch, ambiguous outcome and order.
"""

import email.message
import hashlib
import json
import typing as typ

import pytest
from release_admission_gate import (
    AdmissionContext,
    publish_candidate,
)
from release_admit import admit_report_file
from release_candidate_support import (
    release_candidate_dir,
    sha256,
)
from release_cases import case_features, required_cases
from release_command import ReleaseGateError
from release_inventory import CandidateSet, inspect_package_dir
from release_publish import (
    Publisher,
    decode_envelope,
    encode_envelope,
    publish_archives,
)
from release_registry import index_entry, index_path
from release_result import CaseExecution, RunResult

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    import urllib.request
    from pathlib import Path


def _candidate(tmp_path: Path) -> CandidateSet:
    """Return a complete synthetic candidate."""
    package_dir = release_candidate_dir(tmp_path / "repo", tmp_path / "package")
    return inspect_package_dir(tmp_path / "repo", package_dir)


class _FakeRegistry:
    """A fake publish endpoint and sparse index that records every request.

    Attributes
    ----------
    uploads:
        ``(name, version, cksum, authorization)`` for every upload accepted.
    requests:
        Every ``(method, path)`` received.
    """

    def __init__(self, *, index_delay: int = 0, fail_status: int | None = None) -> None:
        """Create the registry with optional index delay or upload failure."""
        self.uploads: list[tuple[str, str, str, str]] = []
        self.requests: list[tuple[str, str]] = []
        self.index: dict[str, dict[str, str]] = {}
        self.index_delay = index_delay
        self.fail_status = fail_status
        self._pending = 0

    def handle_upload(
        self, body: bytes, headers: cabc.Mapping[str, str]
    ) -> tuple[int, bytes]:
        """Decode one envelope, record it, and answer as crates.io does."""
        metadata, crate = decode_envelope(body)
        name = str(metadata["name"])
        version = str(metadata["vers"])
        cksum = hashlib.sha256(crate).hexdigest()
        if self.fail_status is not None:
            return self.fail_status, b'{"errors":[{"detail":"rejected"}]}'
        self.uploads.append((name, version, cksum, headers.get("Authorization", "")))
        self._pending = self.index_delay
        self.index[f"{name}/{version}"] = {"vers": version, "cksum": cksum}
        return 200, b'{"warnings":{}}'

    def lookup(self, name: str, version: str, base: str) -> dict[str, object] | None:
        """Return the published index entry, honouring an indexing delay."""
        if self._pending > 0:
            self._pending -= 1
            return None
        return typ.cast("dict[str, object] | None", self.index.get(f"{name}/{version}"))

    def transport(
        self, url: str, body: bytes, headers: dict[str, str]
    ) -> tuple[int, bytes]:
        """Accept one upload request."""
        self.requests.append(("PUT", url))
        return self.handle_upload(body, headers)


FAKE_TOKEN = "not-a-real-token"  # ruff: ignore[hardcoded-password-string] - fake test value


def _publisher(registry: _FakeRegistry, *, token: str = FAKE_TOKEN) -> Publisher:
    """Return a Publisher wired to *registry* with a deterministic clock."""
    now = {"t": 0.0}

    def _sleep(seconds: float) -> None:
        """Advance the fake clock by *seconds*."""
        now["t"] += seconds

    return Publisher(
        api_base="https://fake.invalid",
        index_base="https://index.fake.invalid",
        token=token,
        transport=registry.transport,
        lookup=registry.lookup,
        sleep=_sleep,
        clock=lambda: now["t"],
        timeout=600.0,
    )


def test_index_path_layout() -> None:
    """Sparse index paths follow crates.io's 1/2/3/2-2 layout."""
    assert index_path("a") == "1/a", index_path("a")
    assert index_path("ab") == "2/ab", index_path("ab")
    assert index_path("abc") == "3/a/abc", index_path("abc")
    assert index_path("rstest-bdd") == "rs/te/rstest-bdd", index_path("rstest-bdd")


def test_envelope_round_trip() -> None:
    """The publish envelope frames JSON metadata and crate bytes little-endian."""
    metadata: dict[str, object] = {"name": "demo", "vers": "0.7.0", "deps": []}
    crate = b"\x00\x01crate-bytes"
    body = encode_envelope(metadata, crate)

    assert body[:4] == len(json.dumps(metadata, separators=(",", ":"))).to_bytes(
        4, "little"
    ), "the JSON length is the first little-endian u32"
    decoded_metadata, decoded_crate = decode_envelope(body)
    assert decoded_metadata == metadata, "metadata round-trips"
    assert decoded_crate == crate, "crate bytes round-trip exactly"


def test_publishes_in_release_order_and_waits_for_index(tmp_path: Path) -> None:
    """Every archive is sent in lading order and each waits for its index entry."""
    candidate = _candidate(tmp_path)
    registry = _FakeRegistry(index_delay=2)

    results = publish_archives(candidate, _publisher(registry))

    assert [name for name, _ in results] == [
        archive.name for archive in candidate.archives
    ], "publish order follows lading.toml"
    assert all(action == "published" for _, action in results), results
    expected = [(a.name, a.version, a.sha256) for a in candidate.archives]
    assert [(n, v, c) for n, v, c, _ in registry.uploads] == expected, (
        "the exact admitted bytes are uploaded"
    )
    assert {auth for *_, auth in registry.uploads} == {FAKE_TOKEN}, (
        "the Authorization header is the token, unprefixed"
    )


def test_resume_skips_checksum_identical_versions(tmp_path: Path) -> None:
    """A published version with the admitted checksum is skipped, not resent."""
    candidate = _candidate(tmp_path)
    registry = _FakeRegistry()
    first = candidate.archives[0]
    registry.index[f"{first.name}/{first.version}"] = {
        "vers": first.version,
        "cksum": first.sha256,
    }

    results = publish_archives(candidate, _publisher(registry))

    assert results[0] == (first.name, "skipped"), results[0]
    assert all(name != first.name for name, *_ in registry.uploads), (
        "a checksum-identical version is not uploaded again"
    )
    assert len(registry.uploads) == len(candidate.archives) - 1, len(registry.uploads)


def test_stops_on_checksum_mismatch(tmp_path: Path) -> None:
    """A published version with different bytes stops the run."""
    candidate = _candidate(tmp_path)
    registry = _FakeRegistry()
    first = candidate.archives[0]
    registry.index[f"{first.name}/{first.version}"] = {
        "vers": first.version,
        "cksum": "0" * 64,
    }

    with pytest.raises(ReleaseGateError, match="already published with checksum"):
        publish_archives(candidate, _publisher(registry))

    assert not registry.uploads, "nothing after a mismatch may be uploaded"


def test_stops_on_rejected_upload(tmp_path: Path) -> None:
    """A non-2xx upload response stops the run."""
    candidate = _candidate(tmp_path)
    registry = _FakeRegistry(fail_status=400)

    with pytest.raises(ReleaseGateError, match="returned HTTP 400"):
        publish_archives(candidate, _publisher(registry))


class _NeverIndexedRegistry(_FakeRegistry):
    """A registry whose sparse index never confirms an upload."""

    def lookup(self, name: str, version: str, base: str) -> dict[str, object] | None:
        """Report every version as absent from the index."""
        return None


def test_stops_when_index_never_shows_expected_checksum(tmp_path: Path) -> None:
    """An ambiguous upload (index never confirms) stops the run."""
    candidate = _candidate(tmp_path)
    registry = _NeverIndexedRegistry()

    with pytest.raises(ReleaseGateError, match="was not indexed"):
        publish_archives(candidate, _publisher(registry))

    assert len(registry.uploads) == 1, "the run stops after the ambiguous upload"


def test_index_entry_parses_sparse_index_json_lines(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The sparse-index lookup reads a served JSON-lines file, with 404 as None."""
    import urllib.error
    import urllib.request

    candidate = _candidate(tmp_path)
    archive = candidate.by_name["rstest-bdd"]
    served: dict[str, str] = {
        index_path("rstest-bdd"): json.dumps({"vers": "0.6.0", "cksum": "1" * 64})
        + "\n"
        + json.dumps({"vers": "0.7.0", "cksum": archive.sha256})
        + "\n"
    }

    class FakeResponse:
        """Minimal context-managed response for the sparse index body."""

        def __init__(self, body: str) -> None:
            """Store *body* as the encoded response bytes."""
            self._body = body.encode("utf-8")

        def read(self) -> bytes:
            """Return the encoded response body."""
            return self._body[:]

        def __enter__(self) -> FakeResponse:
            """Enter the response context."""
            return self

        def __exit__(self, *exc: object) -> None:
            """Leave the response context without suppressing errors."""

    def fake_urlopen(
        request: urllib.request.Request, timeout: float = 0
    ) -> FakeResponse:
        """Serve *served* for the fake index host, with a 404 elsewhere."""
        host = "http://index.fake.invalid"
        path = request.full_url.removeprefix(host).lstrip("/")
        if path not in served:
            raise urllib.error.HTTPError(
                request.full_url, 404, "Not Found", email.message.Message(), None
            )
        return FakeResponse(served[path])

    monkeypatch.setattr(urllib.request, "urlopen", fake_urlopen)

    entry = index_entry("rstest-bdd", "0.7.0", "http://index.fake.invalid")
    missing = index_entry("rstest-bdd", "0.7.1", "http://index.fake.invalid")

    assert entry is not None, "the published version is found"
    assert entry["cksum"] == archive.sha256, entry
    assert missing is None, "an absent version is None, not an error"


def test_publish_candidate_admits_before_upload(tmp_path: Path) -> None:
    """The guarded publisher uploads only after admission passes."""
    candidate = _candidate(tmp_path)
    registry = _FakeRegistry()
    report = {
        "schema_version": 1,
        "source_revision": "abc123",
        "target": "x86_64-unknown-linux-gnu",
        "release_version": "0.7.0",
        "toolchains": {
            "1.88": "rustc 1.88.0",
            "1.89": "rustc 1.89.0",
            "1.100": "rustc 1.100.0",
        },
        "cargo_versions": {
            "1.88": "cargo 1.88.0",
            "1.89": "cargo 1.89.0",
            "1.100": "cargo 1.100.0",
        },
        "archives": [a.to_json() for a in candidate.archives],
        "cases": [
            {
                "name": case.name,
                "floor": case.floor,
                "features": list(case_features(case)),
                "verdict": RunResult(
                    case=case.name,
                    mode="2",
                    policy="allow",
                    floor=case.floor,
                    status="pass",
                ).to_json(),
                "control": RunResult(
                    case=case.name,
                    mode="3",
                    policy="fallback",
                    floor=case.floor,
                    status="pass",
                    stage="graph-only",
                ).to_json(),
            }
            for case in required_cases()
        ],
        "verdict": "pass",
    }
    report_path = tmp_path / "report.json"
    report_path.write_text(json.dumps(report), encoding="utf-8")

    results = publish_candidate(
        candidate,
        _publisher(registry),
        AdmissionContext(
            report_path=report_path,
            revision="abc123",
            target="x86_64-unknown-linux-gnu",
            toolchains={
                "1.88": "rustc 1.88.0",
                "1.89": "rustc 1.89.0",
                "1.100": "rustc 1.100.0",
            },
            cargo_versions={
                "1.88": "cargo 1.88.0",
                "1.89": "cargo 1.89.0",
                "1.100": "cargo 1.100.0",
            },
        ),
    )

    assert len(results) == len(candidate.archives), "all archives uploaded"
    assert len(registry.uploads) == len(candidate.archives), len(registry.uploads)


def test_admit_report_file_refuses_before_upload(tmp_path: Path) -> None:
    """Direct admission rejects a raw candidate with no report file."""
    candidate = _candidate(tmp_path)

    with pytest.raises(ReleaseGateError, match="cannot read qualification report"):
        admit_report_file(tmp_path / "absent.json", candidate)


def test_digest_matches_written_archive_digest(tmp_path: Path) -> None:
    """The support writer's digest agrees with release_archives' digester."""
    candidate = _candidate(tmp_path)
    for archive in candidate.archives:
        assert archive.sha256 == sha256(archive.path), archive.name


def test_case_execution_unused_helper() -> None:
    """CaseExecution is exported for report building."""
    verdict = RunResult(case="x", mode="2", policy="allow", floor="1.88", status="pass")
    execution = CaseExecution(verdict=verdict)
    assert execution.control is None, execution.control
