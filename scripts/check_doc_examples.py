#!/usr/bin/env python3
"""Check that public API functions document a fenced code example.

A public API function is one a consumer can name without knowing the
implementation layout: a non-``#[doc(hidden)]`` crate-root re-export, a
locally-defined ``pub fn`` in a crate's ``lib.rs``, or a procedural-macro entry
point. The checker resolves local re-exports to the item that defines them, so
the example is looked for on the definition rather than on the ``pub use``
statement. Re-exports that resolve outside the workspace are skipped; those
items are checked where they are defined.

The parsing and resolution rules live in ``doc_examples_parsing.py``. This
module owns the allowlist, the report, and the command-line exit codes.

Usage
-----
python3 scripts/check_doc_examples.py [ROOT]

``ROOT`` defaults to the repository that contains this script. The allowlist
(``scripts/doc-examples-allowlist.txt``) records items that predate the rule.
Each entry is ``<repository-relative path>:<item name>``; lines starting with
``#`` and blank lines are ignored.

Exit codes
----------
0
    Every public API function has a fenced example, and every allowlist entry
    still matches a missing example.
1
    A public API function has no fenced example, an allowlist entry no longer
    matches a missing example, or a source file could not be read.

The allowlist is a burn-down ledger: when an item gains an example, delete its
entry in the same change. Prefer writing the example over extending the list.
"""

import argparse
import sys
import typing as typ
from pathlib import Path

from doc_examples_parsing import has_fenced_example
from doc_examples_resolution import identify, public_api_functions

if typ.TYPE_CHECKING:
    import collections.abc as cabc

ALLOWLIST_FILE = "scripts/doc-examples-allowlist.txt"
DESCRIPTION = "Check that public API functions document a fenced code example."


def load_allowlist(root: Path) -> set[str]:
    """Load the documented-example allowlist, ignoring comments and blanks."""
    allowlist_path = root / ALLOWLIST_FILE
    if not allowlist_path.exists():
        return set()
    return {
        stripped
        for line in allowlist_path.read_text(encoding="utf-8").splitlines()
        if (stripped := line.strip()) and not stripped.startswith("#")
    }


def check_allowlist_integrity(allowlist: set[str], violations: set[str]) -> list[str]:
    """Return allowlist entries that no longer match a real violation."""
    return sorted(allowlist - violations)


def report(unlisted: cabc.Sequence[str], stale: cabc.Sequence[str]) -> None:
    """Write the violation report to standard error."""
    if unlisted:
        print(
            "Public API functions without a fenced code example:",
            file=sys.stderr,
        )
        for entry in unlisted:
            print(f"  {entry}", file=sys.stderr)
        print(
            "Add a fenced example to the item's /// block, or record a tracked "
            f"gap in {ALLOWLIST_FILE}.",
            file=sys.stderr,
        )
    if stale:
        print(
            "Allowlist entries no longer match a missing example:",
            file=sys.stderr,
        )
        for entry in stale:
            print(f"  {entry}", file=sys.stderr)
        print(
            "Delete each entry; the allowlist may only shrink.",
            file=sys.stderr,
        )


def parse_root(argv: cabc.Sequence[str] | None) -> Path | None:
    """Parse the optional repository root from the command line."""
    parser = argparse.ArgumentParser(description=DESCRIPTION)
    parser.add_argument(
        "root",
        nargs="?",
        type=Path,
        default=None,
        help="repository root (defaults to the directory containing this script)",
    )
    return parser.parse_args(argv).root


def main(argv: cabc.Sequence[str] | None = None, *, root: Path | None = None) -> int:
    """Run the checker and return its exit code."""
    default_root = Path(__file__).resolve().parents[1]
    repository = (root or parse_root(argv) or default_root).resolve()
    if not repository.is_dir():
        print(f"repository root is not a directory: {repository}", file=sys.stderr)
        return 1
    allowlist = load_allowlist(repository)
    try:
        items = public_api_functions(repository)
    except (OSError, UnicodeDecodeError) as error:
        print(f"could not read a Rust source file: {error}", file=sys.stderr)
        return 1
    violations = {
        identify(repository, item)
        for item in items
        if not has_fenced_example(item.docs)
    }
    unlisted = sorted(violations - allowlist)
    stale = check_allowlist_integrity(allowlist, violations)
    report(unlisted, stale)
    return 1 if unlisted or stale else 0


if __name__ == "__main__":
    sys.exit(main())
