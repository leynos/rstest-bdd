#!/usr/bin/env python3
"""Validate generated trybuild manifests against their real source inputs.

A generated project that silently lost a feature, a workspace dependency, the
self library dependency, or picked up a relative path would warm a different
cache graph from the timed trybuild run. The driver validates every generated
manifest before staging it, and tests exercise the validator with broken inputs
as negative controls.
"""

import tomllib
from pathlib import Path

from warm_fixture_errors import fail
from warm_fixture_manifest import (
    TrybuildInput,
    feature_map,
    fix_dependency_map,
    load_manifest,
    source_directory,
)


def _source_features(inputs: TrybuildInput) -> set[str]:
    """Return the source manifest's feature names."""
    manifest = load_manifest(inputs.source_manifest)
    return set(feature_map(manifest.get("features")))


def _as_dict(value: object) -> dict[str, object]:
    """Return *value* when it is a mapping, otherwise an empty mapping."""
    if not isinstance(value, dict):
        return {}
    return {str(key): entry for key, entry in value.items()}


def _parse_generated(text: str) -> dict[str, object]:
    """Parse rendered manifest text, naming invalid TOML as a warm-up error."""
    try:
        return tomllib.loads(text)
    except tomllib.TOMLDecodeError as error:
        fail(f"generated trybuild manifest is invalid TOML: {error}")


def _validate_package_fields(
    inputs: TrybuildInput, generated: dict[str, object]
) -> None:
    """Check package identity, feature keys, inert bin and workspace table."""
    package = _as_dict(generated.get("package"))
    if package.get("name") != inputs.project_name or package.get("version") != "0.0.0":
        fail("generated trybuild package identity does not match its project")
    if set(_as_dict(generated.get("features"))) != _source_features(inputs):
        fail("generated trybuild feature set does not match the source manifest")
    if generated.get("bin") != [{"name": inputs.project_name, "path": "main.rs"}]:
        fail("generated trybuild manifest must contain only the inert bin")
    if "workspace" not in generated:
        fail("generated trybuild manifest must contain a workspace table")


def _validate_self_dependency(
    inputs: TrybuildInput, generated_deps: dict[str, object]
) -> None:
    """Check the self library dependency when the source package has a library."""
    if not inputs.has_lib:
        return
    package = _as_dict(load_manifest(inputs.source_manifest).get("package"))
    self_dep = _as_dict(generated_deps.get(package.get("name")))
    if self_dep.get("path") != source_directory(inputs.source_dir):
        fail("generated trybuild manifest lacks the self library dependency")
    if self_dep.get("default-features") is not False:
        fail("generated trybuild self dependency must disable default features")


def validate_generated_manifest(inputs: TrybuildInput, text: str) -> None:
    """Check a rendered manifest against the source and workspace manifests.

    Parameters
    ----------
    inputs : TrybuildInput
        The inputs the manifest was generated from.
    text : str
        Rendered TOML text.
    """
    generated = _parse_generated(text)
    generated_deps = _as_dict(generated.get("dependencies"))
    if "trybuild" in generated_deps:
        fail("generated trybuild manifest still depends on trybuild")
    _validate_package_fields(inputs, generated)
    _validate_self_dependency(inputs, generated_deps)
    _validate_generated_dependency_paths(generated_deps)
    _validate_target_paths(_as_dict(generated.get("target")))
    _validate_workspace_dependencies(inputs, generated, generated_deps)


def _validate_generated_dependency_paths(dependencies: dict[str, object]) -> None:
    """Reject relative or malformed dependency paths."""
    for name, dependency in dependencies.items():
        path = _as_dict(dependency).get("path")
        if isinstance(path, str) and not Path(path).is_absolute():
            fail(f"generated dependency {name} has non-absolute path {path!r}")


def _validate_target_paths(targets: dict[str, object]) -> None:
    """Reject relative dependency paths in target-specific tables."""
    for target, table in targets.items():
        if not isinstance(table, dict):
            continue
        deps = table.get("dependencies")
        if isinstance(deps, dict):
            _validate_generated_dependency_paths(_as_dict(deps))
        if "dev-dependencies" in table:
            fail(f"generated target {target} still has dev-dependencies")


def _source_dependency_map(inputs: TrybuildInput) -> dict[str, dict[str, object]]:
    """Return every source dependency fixed for path comparison."""
    source = load_manifest(inputs.source_manifest)
    dependencies = fix_dependency_map(source.get("dependencies"), inputs.source_dir)
    dependencies.update(
        fix_dependency_map(source.get("dev-dependencies"), inputs.source_dir)
    )
    target_map = source.get("target")
    if isinstance(target_map, dict):
        for table in target_map.values():
            if isinstance(table, dict):
                dependencies.update(
                    fix_dependency_map(table.get("dependencies"), inputs.source_dir)
                )
                dependencies.update(
                    fix_dependency_map(table.get("dev-dependencies"), inputs.source_dir)
                )
    return dependencies


def _validate_workspace_dependencies(
    inputs: TrybuildInput,
    generated: dict[str, object],
    generated_deps: dict[str, object],
) -> None:
    """Check that workspace inheritance has matching definitions."""
    workspace_section = _as_dict(generated.get("workspace"))
    workspace_deps = _as_dict(workspace_section.get("dependencies"))
    used = [
        name
        for name, dependency in generated_deps.items()
        if isinstance(dependency, dict) and dependency.get("workspace") is True
    ]
    missing = [name for name in used if name not in workspace_deps]
    if missing:
        fail(f"workspace dependencies lack generated definitions: {missing!r}")
    source_deps = _source_dependency_map(inputs)
    unused = [
        name
        for name in workspace_deps
        if _as_dict(source_deps.get(name)).get("workspace") is not True
    ]
    if unused:
        fail(f"generated manifest retains unused workspace dependencies: {unused!r}")


def source_has_lib_target(source_dir: Path, manifest_path: Path) -> bool:
    """Return whether the source package has a library target.

    Parameters
    ----------
    source_dir : Path
        Source package directory.
    manifest_path : Path
        Source package manifest path.

    Returns
    -------
    bool
        Whether the package declares a library target.
    """
    return _has_lib_target(source_dir, load_manifest(manifest_path))


def _has_lib_target(source_dir: Path, manifest: dict[str, object]) -> bool:
    """Approximate trybuild's metadata lib-target check from the manifest."""
    return (
        isinstance(manifest.get("lib"), dict)
        or (source_dir / "src" / "lib.rs").is_file()
    )
