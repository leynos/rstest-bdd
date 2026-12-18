#!/usr/bin/env python3
"""Serialize a generated trybuild manifest model as deterministic TOML.

The manifest model is built by :mod:`warm_fixture_manifest` with trybuild's
field order and filtering rules already applied. This module renders that model
with explicit table sections so the output is stable and readable.
"""

import re

from warm_fixture_errors import fail

_BARE_KEY = re.compile(r"^[A-Za-z0-9_-]+$")

_KNOWN_DEPENDENCY_FIELDS = {
    "version",
    "path",
    "optional",
    "default-features",
    "features",
    "git",
    "branch",
    "tag",
    "rev",
    "workspace",
}


def _toml_string(value: str) -> str:
    """Encode a basic TOML string."""
    escaped = value.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n")
    return f'"{escaped}"'


def _toml_key(key: str) -> str:
    """Encode a TOML key, quoting non-bare keys."""
    return key if _BARE_KEY.match(key) else _toml_string(key)


def _toml_value(value: object) -> str:
    """Encode a scalar, list, or simple inline table as TOML."""
    match value:
        case bool():
            return "true" if value else "false"
        case str():
            return _toml_string(value)
        case int() | float():
            return str(value)
        case list():
            return "[" + ", ".join(_toml_value(item) for item in value) + "]"
        case dict():
            pairs = ", ".join(
                f"{_toml_key(str(key))} = {_toml_value(item)}"
                for key, item in value.items()
            )
            return "{" + pairs + "}"
        case _:
            fail(f"unsupported TOML value: {value!r}")
    return ""  # pragma: no cover - fail always raises.


def _copy_present(
    ordered: dict[str, object], dependency: dict[str, object], keys: tuple[str, ...]
) -> None:
    """Copy the first list of optional scalar fields when present."""
    for key in keys:
        if dependency.get(key) is not None:
            ordered[key] = dependency[key]


def _dependency_fields(dependency: dict[str, object]) -> dict[str, object]:
    """Order dependency fields as trybuild's serializer does."""
    ordered: dict[str, object] = {}
    _copy_present(ordered, dependency, ("version", "path"))
    if dependency.get("optional") is True:
        ordered["optional"] = True
    if dependency.get("default-features") is not None:
        ordered["default-features"] = dependency["default-features"]
    features = dependency.get("features")
    if isinstance(features, list) and features:
        ordered["features"] = features
    _copy_present(ordered, dependency, ("git", "branch", "tag", "rev"))
    if dependency.get("workspace") is True:
        ordered["workspace"] = True
    ordered.update({
        key: dependency[key]
        for key in sorted(dependency)
        if key not in _KNOWN_DEPENDENCY_FIELDS
    })
    return ordered


def _emit_dependency_table(
    lines: list[str], header_prefix: str, dependency: dict[str, object]
) -> None:
    """Append one dependency table."""
    fields = _dependency_fields(dependency)
    lines.extend(("", f"[{header_prefix}]"))
    for key, value in fields.items():
        lines.append(f"{_toml_key(key)} = {_toml_value(value)}")


def _render_header(lines: list[str], model: dict[str, object]) -> None:
    """Render top-level ``cargo-features`` when present."""
    cargo_features = model.get("cargo_features")
    if isinstance(cargo_features, list) and cargo_features:
        lines.append(f"cargo-features = {_toml_value(cargo_features)}")


def _render_package(lines: list[str], package: object) -> None:
    """Render the ``[package]`` table."""
    if not isinstance(package, dict):
        fail("manifest model has no package table")
    lines.extend(("", "[package]"))
    for key, value in package.items():
        lines.append(f"{_toml_key(key)} = {_toml_value(value)}")


def _render_features(lines: list[str], features: object) -> None:
    """Render the ``[features]`` table when non-empty."""
    if not isinstance(features, dict) or not features:
        return
    lines.extend(("", "[features]"))
    lines.extend(
        f"{_toml_key(key)} = {_toml_value(features[key])}" for key in sorted(features)
    )


def _render_dependency_map(lines: list[str], header: str, dependencies: object) -> None:
    """Render sorted dependency tables under *header*."""
    if not isinstance(dependencies, dict):
        return
    for name in sorted(dependencies):
        _emit_dependency_table(lines, f"{header}.{_toml_key(name)}", dependencies[name])


def _render_targets(lines: list[str], targets: object) -> None:
    """Render target-specific dependency tables."""
    if not isinstance(targets, dict):
        return
    for target_name in sorted(targets):
        header = f"target.{_toml_key(target_name)}.dependencies"
        _render_dependency_map(lines, header, targets[target_name])


def _render_bin(lines: list[str], project_name: object) -> None:
    """Render the single inert binary."""
    lines.extend((
        "",
        "[[bin]]",
        f"name = {_toml_value(project_name)}",
        'path = "main.rs"',
    ))


def _render_workspace(lines: list[str], workspace_dependencies: object) -> None:
    """Render the ``[workspace]`` table and its retained dependencies."""
    lines.extend(("", "[workspace]"))
    _render_dependency_map(lines, "workspace.dependencies", workspace_dependencies)


def _render_section_map(lines: list[str], section: str, entries: object) -> None:
    """Render a workspace patch or replace table."""
    if not isinstance(entries, dict):
        return
    if section == "replace":
        _render_dependency_map(lines, "replace", entries)
        return
    for registry in sorted(entries):
        _render_dependency_map(lines, f"patch.{_toml_key(registry)}", entries[registry])


def render_model(model: dict[str, object]) -> str:
    """Render a generated trybuild manifest model as TOML text.

    Parameters
    ----------
    model : cabc.Mapping[str, object]
        Model produced by ``warm_fixture_manifest``.

    Returns
    -------
    str
        Deterministic TOML text ending with a newline.
    """
    lines: list[str] = []
    _render_header(lines, dict(model))
    _render_package(lines, model.get("package"))
    _render_features(lines, model.get("features"))
    _render_dependency_map(lines, "dependencies", model.get("dependencies"))
    _render_targets(lines, model.get("targets"))
    package = model.get("package")
    _render_bin(lines, package.get("name") if isinstance(package, dict) else None)
    _render_workspace(lines, model.get("workspace_dependencies"))
    _render_section_map(lines, "patch", model.get("patch"))
    _render_section_map(lines, "replace", model.get("replace"))
    return "\n".join(lines).lstrip("\n") + "\n"
