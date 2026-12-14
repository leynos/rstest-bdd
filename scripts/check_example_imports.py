#!/usr/bin/env python3
"""
Check that the workspace examples stay copyable and reach the prelude.

The examples are the code users copy from, so an import that the facade makes
unnecessary teaches the wrong shape, and a dependency that is not published
leaves the copied file unresolvable. Roadmap 11.2.2's finish line names the
prelude rather than the crate root, and these claims enforce it:

* No example manifest declares ``rstest-bdd-macros``, under that name, as a
  renamed ``package``, or through an entry inherited from the workspace, in
  any dependency table including a target-specific one. This half is
  unconditional, because declaring the crate is what lets a downstream crate
  reach past the facade.
* No example manifest renames the facade dependency. The source rule looks
  for imports of ``rstest_bdd``, so a local key such as ``bdd`` would hide
  every import the example makes.
* No example manifest declares ``rstest-bdd-test-macros`` in any of those
  spellings either. That crate is unpublished, so an example naming it teaches
  a dependency a copied manifest cannot resolve.
* The source-side claims live in :mod:`example_sources`: a source may name no
  unpublished crate, and one that writes an attribute the facade provides must
  reach the facade through the prelude alone.

The manifest half reports when it finds no subject at all, as the source half
does. A gate whose search silently matches nothing would otherwise pass for the
wrong reason.

Usage
-----
python3 scripts/check_example_imports.py

Exit codes
----------
0
    Every example reaches `rstest-bdd` through the prelude and names no
    unpublished crate.
1
    A manifest or source violates either claim, a file could not be read, or
    the scan found nothing to check.
"""

import sys
import tomllib
from pathlib import Path

from example_dependencies import (
    declared_dependencies,
    dependency_aliases,
    dependency_keys,
)
from example_sources import (
    EXAMPLES,
    FACADE_CRATE,
    MACROS_CRATE,
    ROOT_PREFIX,
    TEST_MACROS_CRATE,
    example_directories,
    source_violations,
)


def manifest_violations(root: Path) -> list[str]:
    """
    Report every example manifest that declares a forbidden crate.

    Parameters
    ----------
    root : Path
        The repository root.

    Returns
    -------
    list[str]
        Human-readable violations; empty when every example is compliant.
    """
    examples = example_directories(root)
    if not examples:
        return [f"found no example crates beneath {root / EXAMPLES}"]

    try:
        aliases = dependency_aliases(root)
    except (OSError, UnicodeError, tomllib.TOMLDecodeError) as error:
        manifest = root / "Cargo.toml"
        return [f"{manifest}: could not be read: {error}"]
    violations: list[str] = []
    for example in examples:
        violations.extend(_example_manifest_violations(example, aliases))
    return violations


def _example_manifest_violations(example: Path, aliases: dict[str, str]) -> list[str]:
    """Report what one example manifest declares against the policy."""
    manifest = example / "Cargo.toml"
    if not manifest.is_file():
        return [f"{manifest}: example crate has no manifest"]
    try:
        declared = declared_dependencies(manifest, aliases)
        renamed = dependency_keys(manifest, FACADE_CRATE, aliases) - {FACADE_CRATE}
    except (OSError, UnicodeError, tomllib.TOMLDecodeError) as error:
        return [f"{manifest}: could not be read: {error}"]
    violations: list[str] = []
    if renamed:
        names = ", ".join(f"`{name}`" for name in sorted(renamed))
        violations.append(
            f"{manifest}: declares the {FACADE_CRATE} facade as {names}; "
            "declare it under its own name so the source rule can see "
            f"`{ROOT_PREFIX}` imports"
        )
    if MACROS_CRATE in declared:
        violations.append(
            f"{manifest}: names {MACROS_CRATE}; the {FACADE_CRATE} facade "
            "re-exports it, so no example should depend on it"
        )
    if TEST_MACROS_CRATE in declared:
        violations.append(
            f"{manifest}: names {TEST_MACROS_CRATE}; the crate is "
            "unpublished, so a copy of the example cannot resolve it"
        )
    return violations


def check_example_imports(root: Path) -> list[str]:
    """
    Return every violation of the examples' copyable-import policy.

    Parameters
    ----------
    root : Path
        The repository root.

    Returns
    -------
    list[str]
        Manifest violations followed by source violations.
    """
    return manifest_violations(root) + source_violations(root)


def main() -> int:
    """Check the example crates and report violations."""
    root = Path(__file__).resolve().parents[1]
    violations = check_example_imports(root)
    for violation in violations:
        print(violation, file=sys.stderr)
    return 1 if violations else 0


if __name__ == "__main__":
    sys.exit(main())
