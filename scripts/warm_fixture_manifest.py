#!/usr/bin/env python3
"""Generate the dependency manifest trybuild uses for its test projects.

Trybuild's pinned implementation reads the source package manifest and the
workspace manifest, rewrites their dependencies and writes a standalone
generated package containing an inert binary. This module reproduces those
rules without invoking trybuild's test API, validates the result against the
real source manifest, and serializes a deterministic TOML manifest.
"""

import dataclasses
import tomllib
from pathlib import Path

from warm_fixture_errors import fail

#: Exact bytes trybuild writes for the inert binary's ``main.rs``.
MAIN_RS_BYTES = b"#![allow(unused_crate_dependencies, missing_docs)]\nfn main() {}\n"


@dataclasses.dataclass(frozen=True, slots=True)
class TrybuildInput:
    """The manifests and identity that define one generated trybuild project."""

    workspace_manifest: Path
    source_manifest: Path
    source_dir: Path
    project_name: str
    has_lib: bool


def load_manifest(path: Path) -> dict[str, object]:
    """Read a TOML manifest, naming *path* on failure."""
    try:
        with path.open("rb") as handle:
            return tomllib.load(handle)
    except (OSError, tomllib.TOMLDecodeError) as error:
        fail(f"cannot read manifest {path}: {error}")


def _dependency(raw: object) -> dict[str, object]:
    """Normalize a TOML dependency into trybuild's field dictionary."""
    if isinstance(raw, str):
        return {"version": raw, "default-features": True}
    if not isinstance(raw, dict):
        fail(f"unsupported dependency value: {raw!r}")
    return dict(raw)


def fix_dependency_map(raw: object, base_dir: Path) -> dict[str, dict[str, object]]:
    """Fix a dependency map the way trybuild's ``get_manifest`` does.

    Parameters
    ----------
    raw : object
        Raw TOML dependency table value.
    base_dir : Path
        Directory used to resolve relative path dependencies.

    Returns
    -------
    dict[str, dict[str, object]]
        Dependency entries with path values made absolute and trybuild removed.
    """
    if not isinstance(raw, dict):
        return {}
    fixed: dict[str, dict[str, object]] = {}
    for name, value in raw.items():
        if name == "trybuild":
            continue
        dependency = _dependency(value)
        path = dependency.get("path")
        if isinstance(path, str):
            dependency["path"] = _directory_path(base_dir, path)
        fixed[name] = dependency
    return fixed


def _directory_path(base_dir: Path, relative: str) -> str:
    """Join as ``Directory::new(base.join(path))`` and keep a trailing slash."""
    candidate = Path(relative)
    joined = candidate if candidate.is_absolute() else base_dir / candidate
    text = str(joined)
    return text if text.endswith("/") else f"{text}/"


def source_directory(source_dir: Path) -> str:
    """Return the source manifest directory as a trybuild ``Directory``.

    Parameters
    ----------
    source_dir : Path
        Source package directory.

    Returns
    -------
    str
        The directory text with a trailing slash.
    """
    text = str(source_dir)
    return text if text.endswith("/") else f"{text}/"


def _fix_patches(
    raw: object, base_dir: Path
) -> dict[str, dict[str, dict[str, object]]]:
    """Fix workspace ``[patch]`` entries, removing trybuild."""
    if not isinstance(raw, dict):
        return {}
    result: dict[str, dict[str, dict[str, object]]] = {}
    for registry, entries in raw.items():
        if not isinstance(entries, dict):
            continue
        fixed_entries: dict[str, dict[str, object]] = {}
        for name, raw_entry in entries.items():
            if name == "trybuild" or not isinstance(raw_entry, dict):
                continue
            entry = dict(raw_entry)
            if isinstance(entry.get("path"), str):
                entry["path"] = str(base_dir / entry["path"])
            fixed_entries[name] = entry
        result[registry] = fixed_entries
    return result


def _fix_replacements(raw: object, base_dir: Path) -> dict[str, dict[str, object]]:
    """Fix workspace ``[replace]`` entries, removing trybuild."""
    if not isinstance(raw, dict):
        return {}
    result: dict[str, dict[str, object]] = {}
    for name, raw_entry in raw.items():
        if name == "trybuild" or not isinstance(raw_entry, dict):
            continue
        entry = dict(raw_entry)
        if isinstance(entry.get("path"), str):
            entry["path"] = str(base_dir / entry["path"])
        result[name] = entry
    return result


def _source_manifest_data(
    manifest: dict[str, object], source_dir: Path
) -> dict[str, object]:
    """Return the source fields trybuild consumes, with dependency paths fixed."""
    package = manifest.get("package")
    if not isinstance(package, dict):
        fail(f"source manifest {source_dir} has no [package] table")
    dependencies = fix_dependency_map(manifest.get("dependencies"), source_dir)
    dev_dependencies = fix_dependency_map(manifest.get("dev-dependencies"), source_dir)
    targets: dict[str, object] = {}
    raw_target = manifest.get("target")
    if isinstance(raw_target, dict):
        for key, table in raw_target.items():
            if not isinstance(table, dict):
                continue
            deps = fix_dependency_map(table.get("dependencies"), source_dir)
            dev_deps = fix_dependency_map(table.get("dev-dependencies"), source_dir)
            deps.update(dev_deps)
            targets[str(key)] = deps
    return {
        "cargo_features": manifest.get("cargo-features", []),
        "package": package,
        "features": manifest.get("features", {}),
        "dependencies": dependencies,
        "dev_dependencies": dev_dependencies,
        "targets": targets,
    }


def _workspace_section(workspace: dict[str, object]) -> dict[str, object]:
    """Return the workspace table, or an empty mapping."""
    section = workspace.get("workspace", {})
    return section if isinstance(section, dict) else {}


def _edition(package: dict[str, object], section: dict[str, object]) -> str:
    """Resolve the generated package edition from source or workspace."""
    edition = package.get("edition")
    workspace_package = section.get("package", {})
    if isinstance(edition, dict) and edition.get("workspace") is True:
        edition = (
            workspace_package.get("edition")
            if isinstance(workspace_package, dict)
            else None
        )
    if not isinstance(edition, str):
        fail("source manifest has no workspace edition")
    return edition


def _merged_dependencies(
    source: dict[str, object],
    inputs: TrybuildInput,
    crate_name: str,
) -> dict[str, dict[str, object]]:
    """Merge source dependencies and dev-dependencies, then add the self dep."""
    dependencies = dict(_dependency_map(source["dependencies"]))
    dependencies.update(_dependency_map(source["dev_dependencies"]))
    if inputs.has_lib:
        dependencies[crate_name] = {
            "path": source_directory(inputs.source_dir),
            "default-features": False,
        }
    return dependencies


def _package_table(source: dict[str, object]) -> dict[str, object]:
    """Return the source package table, or fail when it is absent."""
    package = source.get("package")
    if not isinstance(package, dict):
        fail("source package table disappeared")
    return package


def _resolved_features(
    source: dict[str, object],
    dependencies: dict[str, dict[str, object]],
    targets: dict[str, dict[str, dict[str, object]]],
    inputs: TrybuildInput,
) -> dict[str, list[str]]:
    """Apply trybuild's feature-enable filtering and self prefix."""
    crate_name = str(_package_table(source)["name"])
    features = feature_map(source["features"])
    for feature, enables in features.items():
        retained = [
            item
            for item in enables
            if _keeps_feature_enable(item, dependencies, targets)
        ]
        if inputs.has_lib:
            retained.insert(0, f"{crate_name}/{feature}")
        features[feature] = retained
    return features


def _workspace_dependencies(
    section: dict[str, object],
    workspace_dir: Path,
    dependencies: dict[str, dict[str, object]],
    targets: dict[str, dict[str, dict[str, object]]],
) -> dict[str, dict[str, object]]:
    """Filter workspace dependencies to those referenced with inheritance."""
    raw = fix_dependency_map(section.get("dependencies"), workspace_dir)
    return {
        name: dependency
        for name, dependency in raw.items()
        if _workspace_dependency_used(name, dependencies, targets)
    }


def _generated_model(inputs: TrybuildInput) -> dict[str, object]:
    """Build the trybuild manifest model for *inputs*."""
    workspace = load_manifest(inputs.workspace_manifest)
    source = _source_manifest_data(
        load_manifest(inputs.source_manifest), inputs.source_dir
    )
    section = _workspace_section(workspace)
    package = _package_table(source)
    crate_name = str(package["name"])
    dependencies = _merged_dependencies(source, inputs, crate_name)
    targets = _targets_map(source["targets"])
    features = _resolved_features(source, dependencies, targets, inputs)
    return {
        "cargo_features": source["cargo_features"],
        "package": {
            "name": inputs.project_name,
            "version": "0.0.0",
            "edition": _edition(package, section),
            "publish": False,
        },
        "features": features,
        "dependencies": dependencies,
        "targets": targets,
        "workspace_dependencies": _workspace_dependencies(
            section, inputs.workspace_manifest.parent, dependencies, targets
        ),
        "patch": _fix_patches(workspace.get("patch"), inputs.workspace_manifest.parent),
        "replace": _fix_replacements(
            workspace.get("replace"), inputs.workspace_manifest.parent
        ),
    }


def _dependency_map(raw: object) -> dict[str, dict[str, object]]:
    """Cast a raw dependency mapping into dependency dictionaries."""
    if not isinstance(raw, dict):
        return {}
    return {
        str(key): dict(value) for key, value in raw.items() if isinstance(value, dict)
    }


def _targets_map(raw: object) -> dict[str, dict[str, dict[str, object]]]:
    """Cast a raw target table into target-name to dependency-map dictionaries."""
    if not isinstance(raw, dict):
        return {}
    return {str(key): _dependency_map(value) for key, value in raw.items()}


def feature_map(raw: object) -> dict[str, list[str]]:
    """Cast a feature table into lists of strings.

    Parameters
    ----------
    raw : object
        Raw TOML feature table value.

    Returns
    -------
    dict[str, list[str]]
        Feature names mapped to their string values.
    """
    if not isinstance(raw, dict):
        return {}
    return {
        key: [item for item in value if isinstance(item, str)]
        for key, value in raw.items()
        if isinstance(value, list)
    }


def _keeps_feature_enable(
    item: str,
    dependencies: dict[str, dict[str, object]],
    targets: dict[str, dict[str, dict[str, object]]],
) -> bool:
    """Return whether a feature enable survives trybuild's optional-dep filter."""
    if not item.startswith("dep:"):
        return False
    name = item[len("dep:") :]
    if dependencies.get(name, {}).get("optional") is True:
        return True
    return any(
        target.get(name, {}).get("optional") is True
        for target in targets.values()
        if isinstance(target, dict)
    )


def _workspace_dependency_used(
    name: str,
    dependencies: dict[str, dict[str, object]],
    targets: dict[str, dict[str, dict[str, object]]],
) -> bool:
    """Return whether trybuild retains workspace dependency *name*."""
    if dependencies.get(name, {}).get("workspace") is True:
        return True
    return any(
        target.get(name, {}).get("workspace") is True
        for target in targets.values()
        if isinstance(target, dict)
    )


def render_trybuild_manifest(inputs: TrybuildInput) -> str:
    """Render the generated trybuild manifest for *inputs*.

    Parameters
    ----------
    inputs : TrybuildInput
        Source and workspace manifests plus project identity.

    Returns
    -------
    str
        Deterministic TOML text ending with a newline.
    """
    from warm_fixture_toml import render_model

    return render_model(_generated_model(inputs))
