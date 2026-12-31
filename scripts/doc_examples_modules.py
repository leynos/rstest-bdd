#!/usr/bin/env python3
"""Resolve Rust module paths and ``use`` targets to source files.

``doc_examples_parsing`` reads one file into functions and re-exports. This
module maps a ``use`` path (local, ``crate``/``self``/``super`` rooted, a
sibling workspace crate, or a module alias) to the file that owns the item, so
``doc_examples_resolution`` can follow re-exports across files.
"""

import typing as typ

from doc_examples_parsing import LIB_FILE_NAME, WORKSPACE_CRATE_DIRS, parse_source

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path


def module_file(directory: Path, segment: str) -> Path | None:
    """Resolve one module segment beneath *directory* to its source file."""
    flat = directory / f"{segment}.rs"
    if flat.is_file():
        return flat
    nested = directory / segment / "mod.rs"
    return nested if nested.is_file() else None


def module_directory(path: Path) -> Path:
    """Return the directory in which *path*'s child modules live."""
    if path.stem in {"lib", "mod"}:
        return path.parent
    return path.parent / path.stem


def resolve_module(current: Path, segments: cabc.Sequence[str]) -> Path | None:
    """Resolve module *segments* relative to *current* to a source file."""
    directory = current
    resolved: Path | None = None
    for segment in segments:
        resolved = module_file(directory, segment)
        if resolved is None:
            return None
        directory = module_directory(resolved)
    return resolved


def module_file_for_directory(directory: Path, crate_src: Path) -> Path | None:
    """Return the source file that declares items in *directory*."""
    if directory == crate_src:
        return crate_src / LIB_FILE_NAME
    nested = directory / "mod.rs"
    if nested.is_file():
        return nested
    flat = directory.parent / f"{directory.name}.rs"
    return flat if flat.is_file() else None


def resolve_use_module(
    crate_src: Path, source: Path, module: tuple[str, ...]
) -> Path | None:
    """Resolve a ``use`` path to the file that owns the named item.

    A path is first resolved within the current crate. A first segment that is
    not a local module is then tried as a sibling workspace crate
    (``rstest_bdd_harness`` -> ``crates/rstest-bdd-harness/src``), so a
    cross-crate re-export inside the workspace is followed rather than silently
    skipped.

    Returns
    -------
    Path | None
        The file that owns the named item, or ``None`` when it is not local.
    """
    if not module:
        # An unprefixed braced import resolves in the current scope.
        return source
    head = module[:1]
    if head == ("crate",):
        return _resolve_crate(crate_src, module[1:])
    if head == ("self",):
        return _resolve_self(source, module[1:])
    if head == ("super",):
        return _resolve_super(crate_src, source, module)
    return _resolve_unqualified(crate_src, source, module)


def _resolve_unqualified(
    crate_src: Path, source: Path, module: tuple[str, ...]
) -> Path | None:
    """Resolve a path with no ``crate``/``self``/``super`` root.

    Tries, in order: a local module, a module alias bound in *source*, and a
    sibling workspace crate. The first match wins.

    Returns
    -------
    Path | None
        The file that owns the item, or ``None`` when none match.
    """
    for candidate in (
        resolve_module(module_directory(source), module),
        _resolve_module_alias(crate_src, source, module),
        _resolve_workspace_crate(crate_src, module),
    ):
        if candidate is not None:
            return candidate
    return None


def _resolve_module_alias(
    crate_src: Path, source: Path, module: tuple[str, ...]
) -> Path | None:
    """Resolve *module* through a module re-exported as a binding in *source*.

    A ``pub use rstest_bdd_harness::localization;`` binds ``localization`` as a
    module alias, so a later ``pub use localization::{f};`` resolves against the
    file that alias names. Only a first segment that is a *module* alias is
    followed; an item alias is not a module.

    Returns
    -------
    Path | None
        The aliased module's file (or a deeper module within it), or ``None``.
    """
    _, reexports = parse_source(source)
    head = module[0]
    remaining = module[1:]
    for reexport in reexports:
        if reexport.is_hidden or reexport.target.name == "*":
            continue
        if (reexport.target.alias or reexport.target.name) != head:
            continue
        aliased = _resolve_without_alias(
            crate_src,
            reexport.path,
            (*reexport.target.module, reexport.target.name),
        )
        if aliased is None:
            continue
        return _descend(aliased, remaining)
    return None


def _descend(module_file: Path, remaining: tuple[str, ...]) -> Path | None:
    """Resolve *remaining* segments beneath the *module_file* that owns a module.

    Returns
    -------
    Path | None
        The deeper module's file, ``module_file`` itself when *remaining* is
        empty, or ``None`` when a segment does not resolve.
    """
    if not remaining:
        return module_file
    return resolve_module(module_directory(module_file), remaining)


def _resolve_without_alias(
    crate_src: Path, source: Path, module: tuple[str, ...]
) -> Path | None:
    """Resolve *module* as a local or workspace path, never via an alias.

    Returns
    -------
    Path | None
        The owning file, or ``None`` when it is not a local/workspace module.
    """
    if not module:
        return source
    head = module[:1]
    if head == ("crate",):
        return _resolve_crate(crate_src, module[1:])
    if head == ("self",):
        return _resolve_self(source, module[1:])
    if head == ("super",):
        return _resolve_super(crate_src, source, module)
    local = resolve_module(module_directory(source), module)
    if local is not None:
        return local
    return _resolve_workspace_crate(crate_src, module)


def _resolve_workspace_crate(crate_src: Path, module: tuple[str, ...]) -> Path | None:
    """Resolve *module* against a workspace member crate's ``src``.

    The workspace declares library crates under both ``crates/`` and
    ``examples/``, so a member name is looked up in each directory rather than
    only beside the importing crate.

    Returns
    -------
    Path | None
        The file in the member crate that owns the item, or ``None``.
    """
    # crate_src is ``<root>/<crates|examples>/<name>/src``.
    workspace_root = crate_src.parent.parent.parent
    remaining = module[1:]
    for workspace_dir in WORKSPACE_CRATE_DIRS:
        crate_dir = workspace_root / workspace_dir / module[0].replace("_", "-") / "src"
        if not (crate_dir / LIB_FILE_NAME).is_file():
            continue
        if not remaining:
            return crate_dir / LIB_FILE_NAME
        return resolve_module(crate_dir, remaining)
    return None


def _resolve_crate(crate_src: Path, remaining: tuple[str, ...]) -> Path | None:
    """Resolve a ``crate``-rooted path, whose empty tail is ``lib.rs``."""
    if not remaining:
        return crate_src / LIB_FILE_NAME
    return resolve_module(crate_src, remaining)


def _resolve_self(source: Path, remaining: tuple[str, ...]) -> Path | None:
    """Resolve a ``self``-rooted path, whose empty tail is *source*."""
    if not remaining:
        return source
    return resolve_module(module_directory(source), remaining)


def _resolve_super(
    crate_src: Path, source: Path, module: tuple[str, ...]
) -> Path | None:
    """Resolve a ``super``-rooted path, including a bare ``super``."""
    base = module_directory(source)
    remaining = module
    while remaining[:1] == ("super",):
        base = base.parent
        remaining = remaining[1:]
    if not remaining:
        return module_file_for_directory(base, crate_src)
    return resolve_module(base, remaining)


def crate_root_of(module: Path) -> Path:
    """Return the ``<crate>/src`` directory that owns *module*'s file.

    Returns
    -------
    Path
        The crate's ``src`` directory, whichever crate *module* lives in.
    """
    for parent in module.parents:
        # A workspace crate's `src` sits at `<crates|examples>/<name>/src`, so
        # `src`'s grandparent names the workspace directory. The check reads
        # the candidate `src`'s ancestry rather than the module file's, so a
        # nested module such as `crates/demo/src/api/inner.rs` still finds
        # `crates/demo/src`.
        if parent.name == "src" and parent.parent.parent.name in WORKSPACE_CRATE_DIRS:
            return parent
    return module.parent
