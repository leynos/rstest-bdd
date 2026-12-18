#!/usr/bin/env python3
"""Stage fixture trees, support files and trybuild projects for warm-up.

Every file this module writes is a build input or support file that the real
test preparation writes too: trybuild's generated package, copied feature
files, the scratch rebuild fixtures' rewritten manifests, and the documented
build script. The driver deliberately never writes a preparation ``.stamp``
and never copies a fixture binary or test source into a trybuild project.
"""

import dataclasses
import operator
import shutil
from pathlib import Path

from warm_fixture_errors import fail
from warm_fixture_manifest import (
    MAIN_RS_BYTES,
    TrybuildInput,
    render_trybuild_manifest,
)
from warm_fixture_manifest_validation import validate_generated_manifest

_DOCS_MARKER = "<!-- tested-example: scenarios-build-script -->"
_TOKIO_SOURCE = Path("crates/rstest-bdd-harness-tokio/tests/macro_compile.rs")
_TOKIO_CONST = 'const TEST_MODE_POSITIVE: &str = r#"'
_TOKIO_END = '"#;'


@dataclasses.dataclass(frozen=True, slots=True)
class TrybuildPaths:
    """Paths for one generated trybuild project and its child Cargo target."""

    target_root: Path
    crate_name: str

    @property
    def child_target(self) -> Path:
        """Shared Cargo target directory for trybuild children."""
        return self.target_root / "tests" / "trybuild"

    @property
    def crate_dir(self) -> Path:
        """Generated package directory."""
        return self.child_target / self.crate_name


def stage_trybuild_project(
    inputs: TrybuildInput,
    paths: TrybuildPaths,
    support: str,
) -> Path:
    """Stage one generated trybuild project with its inert bin and support files.

    Parameters
    ----------
    inputs : TrybuildInput
        Source manifests and identity for the generated package.
    paths : TrybuildPaths
        Target layout for the generated project.
    support : str
        Support-file family: ``rstest-bdd``, ``gpui``, ``tokio`` or ``server``.

    Returns
    -------
    Path
        The generated package directory.

    """
    crate_dir = paths.crate_dir
    if crate_dir.exists():
        shutil.rmtree(crate_dir)
    crate_dir.mkdir(parents=True)
    manifest_text = render_trybuild_manifest(inputs)
    validate_generated_manifest(inputs, manifest_text)
    (crate_dir / "Cargo.toml").write_text(manifest_text, encoding="utf-8")
    (crate_dir / "main.rs").write_bytes(MAIN_RS_BYTES)
    lockfile = inputs.workspace_manifest.parent / "Cargo.lock"
    try:
        lock_bytes = lockfile.read_bytes()
    except OSError as error:
        fail(f"cannot copy workspace lockfile {lockfile}: {error}")
    (crate_dir / "Cargo.lock").write_bytes(lock_bytes)
    _stage_support_files(inputs.source_dir, crate_dir, paths, support)
    return crate_dir


def _stage_support_files(
    source_dir: Path, crate_dir: Path, paths: TrybuildPaths, support: str
) -> None:
    """Dispatch support-file staging for one trybuild family."""
    if support == "rstest-bdd":
        _stage_rstest_bdd_features(source_dir, crate_dir, paths)
    elif support == "gpui":
        _stage_gpui_features(source_dir, crate_dir)
    elif support == "tokio":
        _stage_tokio_features(source_dir, crate_dir)
    elif support != "server":
        fail(f"unknown trybuild support family {support!r}")


def _collect_feature_files(directory: Path) -> list[tuple[str, str]]:
    """Collect relative POSIX paths and UTF-8 contents of ``.feature`` files."""
    collected: list[tuple[str, str]] = []
    for path in directory.rglob("*.feature"):
        if not path.is_file():
            continue
        relative = path.relative_to(directory).as_posix()
        try:
            contents = path.read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError) as error:
            fail(f"cannot read staged feature {path}: {error}")
        collected.append((relative, contents))
    collected.sort(key=operator.itemgetter(0))
    return collected


def _write_feature_files(destination: Path, features: list[tuple[str, str]]) -> None:
    """Write collected feature files beneath *destination*."""
    for relative, contents in features:
        target = destination / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(contents, encoding="utf-8")


def _stage_rstest_bdd_features(
    source_dir: Path, crate_dir: Path, paths: TrybuildPaths
) -> None:
    """Stage the core crate's feature trees and non-UTF-8 fixture."""
    workspace_features = paths.child_target / "features"
    if workspace_features.exists():
        shutil.rmtree(workspace_features)
    workspace_features.mkdir(parents=True)
    features = _collect_feature_files(source_dir / "tests" / "features")
    _write_feature_files(workspace_features, features)
    fixtures_dir = source_dir / "tests" / "fixtures_macros"
    _write_feature_files(crate_dir, _collect_feature_files(fixtures_dir))
    raw = fixtures_dir / "invalid_utf8.feature.bin"
    try:
        (crate_dir / "invalid_utf8.feature").write_bytes(raw.read_bytes())
    except OSError as error:
        fail(f"cannot stage non-UTF-8 feature {raw}: {error}")
    auto_features = [
        ("/".join(relative.split("/")[1:]), contents)
        for relative, contents in features
        if relative.split("/", 1)[0] == "auto" and "/" in relative
    ]
    if auto_features:
        _write_feature_files(crate_dir / "tests" / "features" / "auto", auto_features)


def _stage_gpui_features(source_dir: Path, crate_dir: Path) -> None:
    """Stage GPUI's two support features and auto-discovered tree."""
    fixtures = source_dir / "tests" / "fixtures_macros"
    for name in ("basic.feature", "fallible_outline.feature"):
        shutil.copyfile(fixtures / name, crate_dir / name)
    auto = source_dir / "tests" / "features" / "auto"
    if auto.is_dir():
        shutil.copytree(
            auto, crate_dir / "tests" / "features" / "auto", dirs_exist_ok=True
        )


def _stage_tokio_features(source_dir: Path, crate_dir: Path) -> None:
    """Stage Tokio's four support features at the generated crate root."""
    fixtures = source_dir / "tests" / "fixtures_macros"
    for name in (
        "basic.feature",
        "scenarios_harness_tokio_default.feature",
        "scenarios_multi_fallback.feature",
        "empty_policy_e002.feature",
    ):
        shutil.copyfile(fixtures / name, crate_dir / name)


def _normalize_lexically(path: Path) -> Path:
    """Collapse ``..`` and ``.`` components without touching the filesystem."""
    parts: list[str] = []
    for component in path.parts:
        if component == "..":
            if parts and parts[-1] not in {"/", ""}:
                parts.pop()
        elif component != ".":
            parts.append(component)
    return Path(*parts)


def _toml_basic_string(value: str) -> str:
    """Encode one value for the scratch manifest's TOML basic strings."""
    return '"' + value.replace("\\", "\\\\").replace('"', '\\"') + '"'


def _rewrite_manifest_line(line: str, source_dir: Path) -> tuple[str, bool]:
    """Rewrite one manifest line's relative path dependency, if present."""
    marker = 'path = "'
    if marker not in line:
        return line, False
    before, after_marker = line.split(marker, 1)
    if '"' not in after_marker:
        return line, False
    value, tail = after_marker.split('"', 1)
    if Path(value).is_absolute():
        return line, False
    resolved = _normalize_lexically(source_dir / value)
    return f"{before}path = {_toml_basic_string(str(resolved))}{tail}", True


def _rewrite_manifest_path_deps(source_dir: Path, scratch_dir: Path) -> None:
    """Rewrite relative ``path =`` dependencies against the source tree."""
    manifest_path = scratch_dir / "Cargo.toml"
    try:
        text = manifest_path.read_text(encoding="utf-8")
    except OSError as error:
        fail(f"cannot read scratch manifest {manifest_path}: {error}")
    rewritten_lines: list[str] = []
    saw_relative = False
    for line in text.splitlines():
        rewritten, changed = _rewrite_manifest_line(line, source_dir)
        saw_relative = saw_relative or changed
        rewritten_lines.append(rewritten)
    if not saw_relative:
        fail(f"scratch manifest {manifest_path} has no relative path dependencies")
    rewritten = "\n".join(rewritten_lines)
    if '"..' in rewritten:
        fail(f"scratch manifest {manifest_path} still contains relative paths")
    manifest_path.write_text(rewritten, encoding="utf-8")


def _copy_fixture_tree(source: Path, destination: Path) -> None:
    """Copy *source* to a fresh *destination*, skipping generated ``target`` dirs."""
    if destination.exists():
        shutil.rmtree(destination)

    def ignore(directory: str, names: list[str]) -> set[str]:
        """Return generated target directories to skip copying."""
        return {
            name
            for name in names
            if name == "target" and Path(directory, name).is_dir()
        }

    shutil.copytree(source, destination, ignore=ignore)


def stage_rebuild_fixture(workspace_root: Path, shared_target: Path) -> Path:
    """Stage the scratch rebuild-invalidation fixture without writing a stamp.

    Parameters
    ----------
    workspace_root : Path
        Repository root.
    shared_target : Path
        Lexical ``CARGO_TARGET_DIR`` shared with the nested builds.

    Returns
    -------
    Path
        The scratch fixture directory.
    """
    source = (
        workspace_root
        / "crates"
        / "rstest-bdd"
        / "tests"
        / "fixtures"
        / "rebuild_invalidation"
    )
    scratch_root = shared_target / "tests" / "rebuild-invalidation"
    scratch = scratch_root / "fixture"
    _copy_fixture_tree(source, scratch)
    _rewrite_manifest_path_deps(source, scratch)
    feature = scratch / "tests" / "features" / "invalidation.feature"
    shutil.copyfile(source / "tests" / "features" / "invalidation.feature", feature)
    return scratch


def extract_documented_build_script(users_guide: Path) -> str:
    """Extract the ``scenarios-build-script`` Rust example from the guide.

    Parameters
    ----------
    users_guide : Path
        Path to ``docs/users-guide.md``.

    Returns
    -------
    str
        The fenced Rust example body, including its trailing newline.

    """
    try:
        lines = users_guide.read_text(encoding="utf-8").splitlines()
    except OSError as error:
        fail(f"cannot read users guide {users_guide}: {error}")
    try:
        marker_index = next(
            index for index, line in enumerate(lines) if line.strip() == _DOCS_MARKER
        )
    except StopIteration:
        fail(f"documented example marker missing from {users_guide}")
    body: list[str] = []
    in_fence = False
    for line in lines[marker_index + 1 :]:
        if not in_fence:
            if line.strip() == "```rust":
                in_fence = True
            continue
        if line.strip() == "```":
            return "\n".join(body) + "\n"
        body.append(line)
    fail(f"unterminated rust example after {_DOCS_MARKER} in {users_guide}")
    return ""  # pragma: no cover - fail always raises.


def stage_addition_fixture(workspace_root: Path, shared_target: Path) -> Path:
    """Stage the scratch feature-addition fixture and documented build script.

    Parameters
    ----------
    workspace_root : Path
        Repository root.
    shared_target : Path
        Lexical ``CARGO_TARGET_DIR`` shared with the nested builds.

    Returns
    -------
    Path
        The scratch fixture directory.
    """
    source = (
        workspace_root
        / "crates"
        / "rstest-bdd"
        / "tests"
        / "fixtures"
        / "feature_addition"
    )
    scratch_root = shared_target / "tests" / "feature-addition"
    scratch = scratch_root / "fixture"
    _copy_fixture_tree(source, scratch)
    _rewrite_manifest_path_deps(source, scratch)
    added = scratch / "tests" / "features" / "zzz_added.feature"
    added.unlink(missing_ok=True)
    build_script = extract_documented_build_script(
        workspace_root / "docs" / "users-guide.md"
    )
    (scratch / "build.rs").write_text(build_script, encoding="utf-8")
    return scratch


def stage_tokio_positive_source(workspace_root: Path, generated_dir: Path) -> Path:
    """Write Tokio's exact positive test-mode source into the generated crate.

    Parameters
    ----------
    workspace_root : Path
        Repository root.
    generated_dir : Path
        Generated Tokio trybuild project directory.

    Returns
    -------
    Path
        The written source path.
    """
    source_file = workspace_root / _TOKIO_SOURCE
    try:
        text = source_file.read_text(encoding="utf-8")
    except OSError as error:
        fail(f"cannot read Tokio macro compile source {source_file}: {error}")
    start = text.find(_TOKIO_CONST)
    if start < 0:
        fail(f"TEST_MODE_POSITIVE missing from {source_file}")
    start += len(_TOKIO_CONST)
    end = text.find(_TOKIO_END, start)
    if end < 0:
        fail(f"TEST_MODE_POSITIVE has no closing raw string in {source_file}")
    tests_dir = generated_dir / "tests"
    tests_dir.mkdir(parents=True, exist_ok=True)
    destination = tests_dir / "generated_harness_blocks.rs"
    destination.write_text(text[start:end], encoding="utf-8")
    return destination


def remove_file(path: Path) -> None:
    """Remove a staged file if it exists."""
    path.unlink(missing_ok=True)
