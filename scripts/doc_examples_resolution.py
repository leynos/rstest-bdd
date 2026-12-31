#!/usr/bin/env python3
"""Resolve Rust re-exports to the functions they expose at a crate root.

``doc_examples_parsing`` reads one file into functions and re-exports. This
module follows ``use`` paths across files, including aliases and local globs,
and collects the crate-root surface that ``check_doc_examples.py`` checks.
"""

import typing as typ

from doc_examples_modules import crate_root_of, resolve_use_module
from doc_examples_parsing import (
    LIB_FILE_NAME,
    WORKSPACE_CRATE_DIRS,
    FunctionItem,
    ReExport,
    parse_source,
)

if typ.TYPE_CHECKING:
    from pathlib import Path


class Export(typ.NamedTuple):
    """A function exported under a binding name, which may differ from its own."""

    binding: str
    item: FunctionItem


class GlobAccumulator(typ.NamedTuple):
    """Mutable state while collecting one module's glob-visible exports."""

    exports: dict[str, Export]
    claimed: set[str]
    seen: set[Path]


def find_definition(
    crate_src: Path,
    source: Path,
    requested_name: str,
    *,
    visited: set[tuple[Path, str]] | None = None,
) -> FunctionItem | None:
    """Find the local definition of *requested_name* reachable from *source*."""
    seen = visited if visited is not None else set()
    key = (source, requested_name)
    if key in seen:
        return None
    seen.add(key)
    functions, reexports = parse_source(source)
    item = _matching_function(functions, requested_name)
    if item is not None:
        return item
    return _reexported_definition(crate_src, reexports, requested_name, seen)


def _matching_function(
    functions: list[FunctionItem], requested_name: str
) -> FunctionItem | None:
    """Return the visible function named *requested_name*, if present."""
    for item in functions:
        if item.name == requested_name and not item.is_hidden:
            return item
    return None


def _reexported_definition(
    crate_src: Path,
    reexports: list[ReExport],
    requested_name: str,
    seen: set[tuple[Path, str]],
) -> FunctionItem | None:
    """Return the definition reached through *reexports*.

    An explicit ``use`` outranks a glob import of the same name, so explicit
    re-exports are tried before globs regardless of their source order.

    Returns
    -------
    FunctionItem | None
        The resolved definition, or ``None`` when no re-export supplies it.
    """
    explicit = [r for r in reexports if r.target.name != "*"]
    globs = [r for r in reexports if r.target.name == "*"]
    for reexport in (*explicit, *globs):
        item = _reexported_item(crate_src, reexport, requested_name, seen)
        if item is not None:
            return item
    return None


def _reexported_item(
    crate_src: Path,
    reexport: ReExport,
    requested_name: str,
    seen: set[tuple[Path, str]],
) -> FunctionItem | None:
    """Resolve *requested_name* through one re-export, if it matches."""
    if not _reexport_matches(reexport, requested_name):
        return None
    module = resolve_use_module(crate_src, reexport.path, reexport.target.module)
    if module is None:
        return None
    # A glob re-export forwards the requested name; a named one forwards its own.
    forwarded = requested_name if reexport.target.name == "*" else reexport.target.name
    return find_definition(crate_root_of(module), module, forwarded, visited=seen)


def _reexport_matches(reexport: ReExport, requested_name: str) -> bool:
    """Return whether *reexport* can supply *requested_name*.

    Returns
    -------
    bool
        ``False`` for a hidden re-export, or a named one bound to another name.
    """
    if reexport.is_hidden:
        return False
    name = reexport.target.alias or reexport.target.name
    return reexport.target.name == "*" or name == requested_name


def glob_functions(
    crate_src: Path,
    source: Path,
    *,
    visited: set[Path] | None = None,
) -> list[Export]:
    """Collect the exports a local glob re-export of *source* would import.

    Each export carries the binding it is visible under, so an alias in
    *source* (`pub use inner::f as renamed`) contributes `renamed` rather than
    the definition's own name. A name a module defines or re-exports explicitly
    shadows the same name supplied by a glob, at every level.

    Returns
    -------
    list[Export]
        One export per visible binding, in source order.
    """
    seen = visited if visited is not None else set()
    if source in seen:
        return []
    seen.add(source)
    functions, reexports = parse_source(source)
    exports: dict[str, Export] = {
        item.name: Export(binding=item.name, item=item)
        for item in functions
        if not item.is_hidden
    }
    # A locally defined name shadows a glob import of the same name even when
    # the local item is `#[doc(hidden)]`: the hidden definition still claims the
    # name, so a glob cannot substitute a different function under it.
    claimed = set(exports) | {item.name for item in functions}
    state = GlobAccumulator(exports=exports, claimed=claimed, seen=seen)
    explicit = [r for r in reexports if r.target.name != "*"]
    globs = [r for r in reexports if r.target.name == "*"]
    for reexport in (*explicit, *globs):
        _extend_from_reexport(crate_src, reexport, state)
    return list(exports.values())


def _extend_from_reexport(
    crate_src: Path, reexport: ReExport, state: GlobAccumulator
) -> None:
    """Add the exports one re-export contributes to a glob."""
    if reexport.is_hidden:
        # A hidden explicit re-export still binds its name, so a later glob
        # import cannot substitute a different function under it.
        if reexport.target.name != "*":
            state.claimed.add(reexport.target.alias or reexport.target.name)
        return
    module = resolve_use_module(crate_src, reexport.path, reexport.target.module)
    if module is None:
        return
    if reexport.target.name == "*":
        _extend_glob(crate_src, module, state)
    else:
        _extend_named(crate_src, reexport, module, state)


def _extend_glob(crate_src: Path, module: Path, state: GlobAccumulator) -> None:
    """Add every unclaimed export a glob import of *module* contributes."""
    del crate_src  # The module's own crate root governs the glob's paths.
    for export in glob_functions(crate_root_of(module), module, visited=state.seen):
        if export.binding not in state.claimed:
            state.exports.setdefault(export.binding, export)


def _extend_named(
    crate_src: Path, reexport: ReExport, module: Path, state: GlobAccumulator
) -> None:
    """Add the single function a named re-export contributes, under its binding."""
    del crate_src  # The module's own crate root governs the named path.
    binding = reexport.target.alias or reexport.target.name
    item = find_definition(crate_root_of(module), module, reexport.target.name)
    if item is not None and not item.is_hidden:
        state.exports.setdefault(binding, Export(binding=binding, item=item))


def public_api_functions(root: Path) -> list[FunctionItem]:
    """Collect the public API functions defined or re-exported at crate roots.

    Each crate root has its own export namespace, and within it a locally
    defined name takes precedence over a glob import of the same name. Crates
    are therefore collected separately and their results concatenated, so a
    documented `run` in one crate cannot stand in for an undocumented `run` in
    another.

    Returns
    -------
    list[FunctionItem]
        One item per exported name at each crate root beneath *root*.
    """
    exported: list[FunctionItem] = []
    for lib_file in sorted(_workspace_lib_files(root)):
        exported.extend(_crate_exports(lib_file))
    return exported


def _workspace_lib_files(root: Path) -> list[Path]:
    """Return every workspace library crate root beneath *root*.

    The workspace declares library crates in both `crates/` and `examples/`,
    and the documentation policy speaks of "a crate's `lib.rs`" without
    excluding demonstration crates, so both directories are discovered.

    Returns
    -------
    list[Path]
        Each crate root's ``lib.rs``, in no particular directory order.
    """
    lib_files: list[Path] = []
    for parent in WORKSPACE_CRATE_DIRS:
        lib_files.extend(root.glob(f"{parent}/*/src/{LIB_FILE_NAME}"))
    return lib_files


def _crate_exports(lib_file: Path) -> list[FunctionItem]:
    """Collect one crate root's exported functions, keyed by exported name."""
    crate_src = lib_file.parent
    functions, reexports = parse_source(lib_file)
    exports: dict[str, Export] = {
        item.name: Export(binding=item.name, item=item)
        for item in functions
        if not item.is_hidden
    }
    explicit = [r for r in reexports if r.target.name != "*"]
    globs = [r for r in reexports if r.target.name == "*"]
    state = GlobAccumulator(
        exports=exports,
        claimed=_reserved_names(functions, explicit),
        seen=set(),
    )
    # An explicit `use` outranks a glob of the same name, so apply the explicit
    # re-exports first and let the globs fill only the names still unclaimed.
    for reexport in (*explicit, *globs):
        _extend_from_reexport(crate_src, reexport, state)
    return [export.item for export in exports.values()]


def _reserved_names(
    functions: list[FunctionItem], explicit: list[ReExport]
) -> set[str]:
    """Return names bound before any glob: local items and named re-exports.

    A local name (even `#[doc(hidden)]`) and any name an explicit `use` binds
    both shadow a glob import of that name, so neither may be supplied by a
    glob, even when the explicit re-export resolves to nothing local or hidden.

    Returns
    -------
    set[str]
        The binding names that no glob import may claim.
    """
    return {item.name for item in functions} | {
        r.target.alias or r.target.name for r in explicit
    }


def _insert(
    names: dict[str, FunctionItem], exported_name: str, item: FunctionItem
) -> None:
    """Claim *exported_name* unless the root already exports that name."""
    if not item.is_hidden:
        names.setdefault(exported_name, item)


def identify(root: Path, item: FunctionItem) -> str:
    """Return the stable allowlist identity for *item*."""
    return f"{item.path.relative_to(root).as_posix()}:{item.name}"
