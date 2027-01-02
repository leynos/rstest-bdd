"""Build small synthetic ``.crate`` archives for release gate tests.

The release gate inspects normalized manifests inside Cargo package archives.
Writing archives here, rather than depending on a real ``cargo package`` run,
keeps the tests fast and lets a test control every manifest field — including
deliberately wrong versions, floors and path overrides.
"""

import dataclasses as dc
import gzip
import hashlib
import io
import tarfile
import typing as typ

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path


@dc.dataclass(frozen=True, slots=True)
class CrateOptions:
    """Optional manifest and member additions for a synthetic archive.

    Attributes
    ----------
    dependencies:
        Dependency name to inline table text.
    publish:
        Raw ``publish`` value, or ``None`` to omit the key.
    extra:
        Additional raw TOML appended after the ``[package]`` table.
    files:
        Extra relative member path to content.
    """

    dependencies: cabc.Mapping[str, str] = dc.field(default_factory=dict)
    publish: str | None = None
    extra: str = ""
    files: cabc.Mapping[str, str] = dc.field(default_factory=dict)


def manifest_text(
    spec: ManifestSpec | str,
    *,
    options: CrateOptions | None = None,
) -> str:
    """Render a normalized package manifest.

    Parameters
    ----------
    spec:
        Identity of the crate; a bare name uses the default version and floor.
    options:
        Dependency declarations, publish setting, extra TOML and members.

    Returns
    -------
    str
        Manifest text.
    """
    resolved = ManifestSpec(spec) if isinstance(spec, str) else spec
    resolved_options = options or CrateOptions()
    return _render_manifest(resolved, options=resolved_options)


@dc.dataclass(frozen=True, slots=True)
class ManifestSpec:
    """The identity fields of a synthetic crate.

    Attributes
    ----------
    name:
        Package name.
    version:
        Package version.
    rust_version:
        ``rust-version`` value, or ``None`` to omit it.
    """

    name: str
    version: str = "0.7.0"
    rust_version: str | None = "1.88"


def _render_manifest(spec: ManifestSpec, *, options: CrateOptions) -> str:
    """Render the manifest text for *spec*."""
    lines = [
        "[package]",
        f'name = "{spec.name}"',
        f'version = "{spec.version}"',
        'edition = "2024"',
    ]
    if spec.rust_version is not None:
        lines.append(f'rust-version = "{spec.rust_version}"')
    if options.publish is not None:
        lines.append(f"publish = {options.publish}")
    if options.extra:
        lines.extend(["", options.extra.rstrip()])
    if options.dependencies:
        lines.extend(["", "[dependencies]"])
        lines.extend(
            f"{dep} = {declaration}"
            for dep, declaration in options.dependencies.items()
        )
    lines.extend(["", "[lib]", 'path = "src/lib.rs"', ""])
    return "\n".join(lines)


def crate_bytes(
    spec: ManifestSpec,
    manifest: str,
    *,
    stem: str | None = None,
    files: cabc.Mapping[str, str] | None = None,
) -> bytes:
    """Return the gzip-compressed tar bytes of one synthetic ``.crate``."""
    root = stem or f"{spec.name}-{spec.version}"
    tar_buffer = io.BytesIO()
    with tarfile.open(fileobj=tar_buffer, mode="w") as tar:
        _add(tar, f"{root}/Cargo.toml", manifest.encode("utf-8"))
        _add(tar, f"{root}/src/lib.rs", b"")
        for name, content in (files or {}).items():
            _add(tar, f"{root}/{name}", content.encode("utf-8"))
    buffer = io.BytesIO()
    with gzip.GzipFile(filename="", mode="wb", fileobj=buffer, mtime=0) as gz:
        gz.write(tar_buffer.getvalue())
    return buffer.getvalue()


def _add(tar: tarfile.TarFile, name: str, data: bytes) -> None:
    """Add one plain file member to *tar*."""
    info = tarfile.TarInfo(name)
    info.size = len(data)
    tar.addfile(info, io.BytesIO(data))


def write_crate(
    directory: Path,
    spec: ManifestSpec | str,
    *,
    options: CrateOptions | None = None,
) -> Path:
    """Write one synthetic archive into *directory* and return its path.

    Parameters
    ----------
    directory:
        Directory to write the archive into.
    spec:
        Identity of the crate; a bare name uses the default version and floor.
    options:
        Dependency declarations, publish setting, extra TOML and members.

    Returns
    -------
    Path
        The written ``.crate`` file.
    """
    resolved = ManifestSpec(spec) if isinstance(spec, str) else spec
    resolved_options = options or CrateOptions()
    directory.mkdir(parents=True, exist_ok=True)
    manifest = _render_manifest(resolved, options=resolved_options)
    path = directory / f"{resolved.name}-{resolved.version}.crate"
    path.write_bytes(crate_bytes(resolved, manifest, files=resolved_options.files))
    return path


def write_duplicate_crate(
    directory: Path,
    spec: ManifestSpec,
) -> Path:
    """Write a second archive declaring *spec* under a different file stem.

    Returns
    -------
    Path
        The duplicate ``.crate`` file.
    """
    stem = f"{spec.name}-{spec.version}-duplicate"
    manifest = _render_manifest(spec, options=CrateOptions())
    path = directory / f"{stem}.crate"
    path.write_bytes(crate_bytes(spec, manifest, stem=stem))
    return path


@dc.dataclass(frozen=True, slots=True)
class TrainOptions:
    """The version and floor overrides for a synthetic candidate train.

    Attributes
    ----------
    version:
        Library version.
    cli_version:
        CLI version; defaults to *version*.
    library_floor:
        Declared library floor; defaults to the expected 1.88.
    cli_floor:
        Declared CLI floor; defaults to the expected 1.89.
    gpui_floor:
        Declared GPUI adapter floor; defaults to the expected 1.100.
    """

    version: str = "0.7.0"
    cli_version: str | None = None
    library_floor: str | None = "1.88"
    cli_floor: str | None = "1.89"
    gpui_floor: str | None = "1.100"


def release_candidate_dir(
    root: Path,
    package_dir: Path,
    options: TrainOptions | None = None,
) -> Path:
    """Write a repository stub and a complete candidate, returning the dir.

    Parameters
    ----------
    root:
        Temporary directory for the stub repository.
    package_dir:
        Directory the archives are written into.
    options:
        Version and floor overrides.

    Returns
    -------
    Path
        *package_dir*, holding the eight synthetic archives.
    """
    resolved = options or TrainOptions()
    order = (
        "rstest-bdd-patterns",
        "rstest-bdd-policy",
        "rstest-bdd-harness",
        "rstest-bdd-macros",
        "rstest-bdd",
        "rstest-bdd-harness-gpui",
        "rstest-bdd-harness-tokio",
        "cargo-bdd",
    )
    root.mkdir(parents=True, exist_ok=True)
    (root / "lading.toml").write_text(
        "[publish]\norder = [\n" + "".join(f'  "{n}",\n' for n in order) + "]\n",
        encoding="utf-8",
    )
    (root / "Cargo.toml").write_text(
        f'[workspace.package]\nversion = "{resolved.version}"\n', encoding="utf-8"
    )
    for name in order:
        is_cli = name == "cargo-bdd"
        is_gpui = name == "rstest-bdd-harness-gpui"
        version = (
            resolved.cli_version
            if is_cli and resolved.cli_version is not None
            else resolved.version
        )
        if is_cli:
            floor = resolved.cli_floor
        elif is_gpui:
            floor = resolved.gpui_floor
        else:
            floor = resolved.library_floor
        write_crate(package_dir, ManifestSpec(name, version, floor))
    return package_dir


def sha256(path: Path) -> str:
    """Return the hexadecimal SHA-256 of *path*."""
    return hashlib.sha256(path.read_bytes()).hexdigest()
