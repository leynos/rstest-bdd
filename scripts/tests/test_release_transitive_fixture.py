"""Offline fixture: a fresh resolver-2 consumer must not hide a higher floor.

A synthetic directory source holds two releases of a transitive crate: an
older semver-compatible release with a low floor and a newer one with a floor
above the consumer's. Under resolver 2 ``allow`` Cargo selects the highest
semver-compatible release — the one that needs a newer compiler — and the
gate refuses it. A seeded lockfile build and a resolver-3 ``fallback``
resolve both pass, which is exactly why they cannot stand in for the
resolver-2 check. Correcting the published requirement to exclude the newer
release lets the fresh resolver-2 consumer pass.

The fixture is fully offline: the source is a directory of unpacked crates
with ``.cargo-checksum.json`` files, so no registry or network is needed.
Every Cargo child is started through the release gate's Cuprum runner.
"""

import hashlib
import json
import os
import re
import shutil
from pathlib import Path

import pytest
from release_cargo import Cargo
from release_command import ReleaseGateError, run_command
from release_graph import CargoGraph
from release_metadata import parse_metadata, too_new_active
from release_support import resolve
from release_toolchain import Toolchain

pytestmark = pytest.mark.skipif(
    shutil.which("cargo") is None,
    reason="requires a Cargo installation",
)

_HIGH_FLOOR = "1.200.0"


def _crate_dir(vendor: Path, name: str, version: str, rust_version: str) -> None:
    """Write one unpacked directory-source crate with its checksum file."""
    crate = vendor / f"{name}-{version}"
    (crate / "src").mkdir(parents=True)
    manifest = (
        f'[package]\nname = "{name}"\nversion = "{version}"\nedition = "2021"\n'
        f'rust-version = "{rust_version}"\n[lib]\npath = "src/lib.rs"\n'
    )
    (crate / "Cargo.toml").write_text(manifest, encoding="utf-8")
    (crate / "src" / "lib.rs").write_text(
        f'pub const VERSION: &str = "{version}";\n', encoding="utf-8"
    )
    # Hash the bytes Cargo reads; Windows text-mode newline translation
    # would otherwise make the recorded checksum differ from the file on disk.
    files = {
        name: hashlib.sha256((crate / name).read_bytes()).hexdigest()
        for name in ("Cargo.toml", "src/lib.rs")
    }
    (crate / ".cargo-checksum.json").write_text(
        json.dumps({"files": files, "package": None}), encoding="utf-8"
    )


def _workspace(
    root: Path,
    *,
    requirement: str,
    resolver: str,
    policy: str,
) -> None:
    """Write a standalone consumer pinned to the directory source."""
    vendor = root.parent / "vendor"
    (root / "src").mkdir(parents=True)
    (root / "src" / "main.rs").write_text("fn main() {}\n", encoding="utf-8")
    (root / "Cargo.toml").write_text(
        "[package]\n"
        'name = "consumer"\n'
        'version = "0.0.0"\n'
        'edition = "2021"\n'
        'rust-version = "1.88"\n'
        "publish = false\n"
        "[workspace]\n"
        f'resolver = "{resolver}"\n'
        "[dependencies]\n"
        f'platform = "{requirement}"\n',
        encoding="utf-8",
    )
    (root / ".cargo").mkdir()
    (root / ".cargo" / "config.toml").write_text(
        "[resolver]\n"
        f'incompatible-rust-versions = "{policy}"\n'
        "[source.crates-io]\n"
        'replace-with = "vendored-sources"\n'
        "[source.vendored-sources]\n"
        f"directory = {json.dumps(str(vendor), ensure_ascii=False)}\n",
        encoding="utf-8",
    )


def _cargo(workspace: Path) -> Cargo:
    """Return a :class:`Cargo` bound to the offline fixture environment."""
    cargo_bin = Path(shutil.which("cargo") or "")
    home = workspace.parent / "cargo-home"
    home.mkdir(exist_ok=True)
    environment = {
        "PATH": os.environ.get("PATH", ""),
        "CARGO_HOME": str(home),
        "CARGO_TARGET_DIR": str(workspace.parent / "target"),
    }
    return Cargo(Toolchain(version="fixture", cargo=cargo_bin), environment)


def _seed_lock(lockfile: Path, name: str, version: str) -> bool:
    """Pin *name* to *version* in *lockfile*; return whether it was rewritten."""
    text = lockfile.read_text(encoding="utf-8")
    pattern = re.compile(rf'(name = "{re.escape(name)}"\nversion = ")([^"]+)(")')
    replaced = pattern.sub(rf"\g<1>{version}\g<3>", text)
    if replaced == text:
        return False
    lockfile.write_text(replaced, encoding="utf-8")
    return True


def _fixture(tmp_path: Path) -> Path:
    """Create the synthetic two-version source and return the fixture root."""
    vendor = tmp_path / "vendor"
    _crate_dir(vendor, "platform", "1.0.0", "1.70")
    _crate_dir(vendor, "platform", "1.1.0", _HIGH_FLOOR)
    return tmp_path


def _graph(workspace: Path) -> tuple[CargoGraph | None, str, str]:
    """Resolve *workspace* through the gate's own helper."""
    return resolve(_cargo(workspace), workspace)


def _versions(graph: CargoGraph) -> dict[str, str]:
    """Return package name to version for *graph*."""
    return {p.name: p.version for p in graph.packages.values()}


def test_offline_fixture_resolver_2_blocks_high_floor(tmp_path: Path) -> None:
    """A fresh resolver-2 consumer selects the higher-floor release and refuses."""
    root = _fixture(tmp_path)
    workspace = root / "consumer"
    _workspace(workspace, requirement="^1.0", resolver="2", policy="allow")

    graph, _, error = _graph(workspace)

    assert not error, error
    assert graph is not None, "resolve returns a graph"
    assert isinstance(graph, CargoGraph), "resolve returns a graph"
    offenders = too_new_active(graph, "1.88")
    assert [o["name"] for o in offenders] == ["platform"], (
        f"resolver 2 must select the newer release: {offenders}"
    )
    assert _versions(graph)["platform"] == "1.1.0", _versions(graph)
    assert offenders[0]["path"][-1] == "platform 1.1.0", offenders[0]["path"]


def test_offline_fixture_control_resolver_3_fallback_passes(tmp_path: Path) -> None:
    """Resolver 3 fallback picks the compatible release and passes."""
    root = _fixture(tmp_path)
    workspace = root / "consumer"
    _workspace(workspace, requirement="^1.0", resolver="3", policy="fallback")

    graph, _, error = _graph(workspace)

    assert not error, error
    assert graph is not None, "resolve returns a graph"
    assert not too_new_active(graph, "1.88"), "resolver 3 fallback picks 1.0.0"
    assert _versions(graph)["platform"] == "1.0.0", _versions(graph)


def test_offline_fixture_seeded_lockfile_build_passes(tmp_path: Path) -> None:
    """A seeded lockfile at the compatible release passes a locked build."""
    root = _fixture(tmp_path)
    workspace = root / "consumer"
    _workspace(workspace, requirement="^1.0", resolver="2", policy="allow")
    cargo = _cargo(workspace)

    lock = cargo(("generate-lockfile", "--offline"), workspace)
    lock.require("cargo generate-lockfile")
    seeded = _seed_lock(workspace / "Cargo.lock", "platform", "1.0.0")
    assert seeded, "a fresh lockfile names the high release"
    # ``cargo check`` proves the seeded graph compiles; linking is skipped
    # because a Windows CI runner without Visual Studio resolves ``link.exe``
    # to GNU coreutils' ``link``. The gate itself only runs ``cargo check``.
    build = cargo(("check", "--offline", "--locked"), workspace)
    build.require("seeded locked check")
    meta = cargo(
        ("metadata", "--format-version", "1", "--offline", "--locked"), workspace
    )
    meta.require("locked metadata")

    graph = parse_metadata(meta.stdout)
    assert not too_new_active(graph, "1.88"), "the locked compatible release passes"


def test_offline_fixture_corrected_requirement_passes_resolver_2(
    tmp_path: Path,
) -> None:
    """A bounded published requirement excludes the higher-floor release."""
    root = _fixture(tmp_path)
    workspace = root / "consumer"
    _workspace(
        workspace,
        requirement=">=1.0.0, <1.1.0",
        resolver="2",
        policy="allow",
    )

    graph, _, error = _graph(workspace)

    assert not error, error
    assert graph is not None, "resolve returns a graph"
    assert not too_new_active(graph, "1.88"), "the bounded requirement avoids 1.1.0"
    assert _versions(graph)["platform"] == "1.0.0", _versions(graph)


def test_resolve_helper_reports_offender_chain_and_digest(tmp_path: Path) -> None:
    """The shared resolve helper returns the graph with the offender chain."""
    root = _fixture(tmp_path)
    workspace = root / "consumer"
    _workspace(workspace, requirement="^1.0", resolver="2", policy="allow")

    graph, digest, error = _graph(workspace)

    assert not error, error
    assert graph is not None, "resolve returns a graph"
    assert len(digest) == 64, "the generated lockfile digest is recorded"
    offenders = too_new_active(graph, "1.88")
    assert offenders, "the higher-floor release is an offender"
    assert offenders[0]["path"][0].startswith("consumer"), offenders[0]["path"]


def test_resolve_helper_returns_error_on_unresolvable_requirement(
    tmp_path: Path,
) -> None:
    """A requirement no directory crate satisfies reports a resolve failure."""
    root = _fixture(tmp_path)
    workspace = root / "consumer"
    _workspace(workspace, requirement="^9.0", resolver="2", policy="allow")

    graph, _, error = _graph(workspace)

    assert graph is None, "the resolve must fail"
    assert "generate-lockfile failed" in error, error


def test_run_command_reports_nonzero_exit(tmp_path: Path) -> None:
    """The Cuprum wrapper reports a failing command's exit status, not a raise."""
    # ``cmd /c`` on Windows and ``sh -c`` elsewhere both exit with the status
    # their argument names, so the test runs without a POSIX shell on Windows.
    argv = ["cmd", "/c", "exit 3"] if os.name == "nt" else ["/bin/sh", "-c", "exit 3"]
    outcome = run_command(argv, cwd=tmp_path, timeout=30)
    assert outcome.exit_code == 3, outcome
    with pytest.raises(ReleaseGateError, match="failed"):
        outcome.require("fixture command")
