#!/usr/bin/env python3
"""
Locate example crates and apply the source-side copyability rules.

The examples are the code users copy from, so a source may reach `rstest-bdd`
only through its prelude and may not name a crate that is not published. This
module owns the example inventory and those source rules; the command-line
checker owns the manifest half and the report.

* No example source names ``rstest_bdd_test_macros`` at all, whether or not it
  writes a scenario or step attribute. The fixture lint allowance that crate
  provides is spelled out with built-in attributes in the examples, so a copied
  source resolves without it.
* Every example source that writes a scenario or step attribute imports the
  prelude, does not name the crate root, and names no macro crate. Reach is
  matched by path rather than by statement, so a qualified attribute such as
  ``#[rstest_bdd::given(...)]``, a raw ``rstest_bdd_macros::scenarios!(...)``
  call, and a path through a facade alias are caught alongside the ``use``
  forms they replace.
"""

import re
from pathlib import Path

EXAMPLES = Path("examples")
FACADE_CRATE = "rstest-bdd"
ROOT_PREFIX = "rstest_bdd"
MACROS_CRATE = "rstest-bdd-macros"
TEST_MACROS_CRATE = "rstest-bdd-test-macros"
# A scenario or step attribute, written bare or with any path prefix, so
# `#[given(...)]` and `#[rstest_bdd::given(...)]` both select the file. Rust
# ignores whitespace between tokens, so `#[ given(...)]` must select it too.
# An alias prefix such as `#[bdd::given(...)]` selects it as well; whether that
# alias reaches the facade is decided by the rules below.
STEP_ATTRIBUTE_PATH = re.compile(
    r"#\s*\[\s*(?:[A-Za-z_][A-Za-z0-9_]*\s*::\s*)*(?:scenarios|scenario|given|when|then)\b"
)
# A prelude import, whether written directly or as the first item of a grouped
# use tree (`use rstest_bdd::{prelude::given};`). Grouping is a spelling of the
# same import, so both forms satisfy the prelude half of the rule.
PRELUDE_IMPORT_PATH = re.compile(
    rf"\b{ROOT_PREFIX}\s*::\s*(?:\{{[^}}]*\bprelude\b|prelude\b)"
)
PRELUDE_REMEDY = (
    f"an example reaches the facade through `use {ROOT_PREFIX}::prelude::*;` alone"
)

# A path into the facade that is not the prelude. Matching the path rather than
# the `use` statement is what catches a qualified attribute such as
# `#[rstest_bdd::given(...)]`, which reaches the same item without importing it.
# A grouped use tree that contains the prelude is excluded as a whole, because
# `use rstest_bdd::{prelude::given};` imports the same item as the accepted
# direct form.
CRATE_ROOT_PATH = re.compile(
    rf"\b{ROOT_PREFIX}\s*::\s*(?!\{{[^}}]*\bprelude\b|prelude\b)"
)
# Any mention of the macro crate: an import, a qualified attribute, or a raw
# path into a function-like macro such as `rstest_bdd_macros::scenarios!(...)`.
MACROS_CRATE_PATH = re.compile(rf"\b{ROOT_PREFIX}_macros\b")
# The unpublished test-scaffolding crate, which no copyable example may name.
TEST_MACROS_CRATE_PATH = re.compile(rf"\b{ROOT_PREFIX}_test_macros\b")
# A facade import that gives the crate another name, such as
# `use rstest_bdd as bdd;`. The path rule cannot see this form: `bdd::when`
# reaches the crate root without ever spelling `rstest_bdd::`.
FACADE_ALIAS_IMPORT = re.compile(
    rf"\b(?:use|extern\s+crate)\s+{ROOT_PREFIX}\s+as\s+([A-Za-z_][A-Za-z0-9_]*)\s*;"
)

# Each way a source can reach past the prelude, with the remedy to report.
REACH_RULES = (
    (
        MACROS_CRATE_PATH,
        "names the macro crate directly",
        f"import the attributes from the {FACADE_CRATE} facade instead",
    ),
    (
        CRATE_ROOT_PATH,
        f"reaches the {FACADE_CRATE} crate root",
        PRELUDE_REMEDY,
    ),
)


def example_directories(root: Path) -> list[Path]:
    """
    Return the example crate directories beneath *root*, sorted by name.

    Parameters
    ----------
    root : Path
        The repository root.

    Returns
    -------
    list[Path]
        Each directory directly beneath ``examples``; empty when the
        directory does not exist.
    """
    examples = root / EXAMPLES
    if not examples.is_dir():
        return []
    return sorted(path for path in examples.iterdir() if path.is_dir())


def source_files(root: Path) -> list[Path]:
    """
    Return every Rust source of every example crate, sorted by path.

    Parameters
    ----------
    root : Path
        The repository root.

    Returns
    -------
    list[Path]
        Every ``.rs`` file beneath an example crate directory.
    """
    return sorted(
        path for example in example_directories(root) for path in example.rglob("*.rs")
    )


def is_in_scope(source: str) -> bool:
    """
    Return whether *source* is subject to the scenario-import rule.

    A file qualifies by writing an attribute the facade provides, or by naming
    the macro crate at all. The second half matters: without it, a file whose
    only reach past the facade is a macro-crate import would escape the rule
    that exists to catch exactly that.

    Parameters
    ----------
    source : str
        The text of one Rust source file.

    Returns
    -------
    bool
        ``True`` when the scenario-import rule applies to the file.
    """
    return STEP_ATTRIBUTE_PATH.search(source) is not None or (
        MACROS_CRATE_PATH.search(source) is not None
    )


def step_attribute_sources(root: Path) -> list[Path]:
    """
    Return the example sources the scenario-import rule applies to.

    Parameters
    ----------
    root : Path
        The repository root.

    Returns
    -------
    list[Path]
        The in-scope sources, sorted by path.
    """
    return [
        path
        for path in source_files(root)
        if is_in_scope(path.read_text(encoding="utf-8"))
    ]


def _reach_violations(path: Path, source: str) -> list[str]:
    """
    Report every way *source* reaches the facade outside the prelude.

    Parameters
    ----------
    path : Path
        The source file the violations belong to.
    source : str
        The text of that file.

    Returns
    -------
    list[str]
        One violation per distinct form the source uses; empty when it stays
        inside the prelude.
    """
    return [
        f"{path}: {description} ({match.group()!r}); {remedy}"
        for pattern, description, remedy in REACH_RULES
        if (match := pattern.search(source))
    ]


def _alias_violations(path: Path, source: str) -> list[str]:
    """
    Report every facade alias *source* declares, and every use of one.

    Parameters
    ----------
    path : Path
        The source file the violations belong to.
    source : str
        The text of that file.

    Returns
    -------
    list[str]
        One violation for each facade import that renames the crate, plus one
        for each path written through such an alias; empty when the source
        names no alias.
    """
    violations: list[str] = []
    for match in FACADE_ALIAS_IMPORT.finditer(source):
        alias = match.group(1)
        violations.append(
            f"{path}: imports the {FACADE_CRATE} facade as `{alias}`; {PRELUDE_REMEDY}"
        )
        violations.extend(_alias_use_violations(path, alias, source))
    return violations


def _alias_use_violations(path: Path, alias: str, source: str) -> list[str]:
    """
    Report a path into the facade written through *alias*, if there is one.

    Parameters
    ----------
    path : Path
        The source file the violation belongs to.
    alias : str
        The local name the source gave the facade crate.
    source : str
        The text of that file.

    Returns
    -------
    list[str]
        One violation when the alias is used as a path prefix, as in
        ``#[bdd::when(...)]``; empty when it is declared and never used.
    """
    if re.search(rf"\b{re.escape(alias)}::", source) is None:
        return []
    return [
        (
            f"{path}: reaches the {FACADE_CRATE} facade through the alias "
            f"`{alias}`; {PRELUDE_REMEDY}"
        )
    ]


def _test_macros_violations(path: Path, source: str) -> list[str]:
    """
    Report a source that names the unpublished test-macro crate.

    Parameters
    ----------
    path : Path
        The source file the violation belongs to.
    source : str
        The text of that file.

    Returns
    -------
    list[str]
        One violation when the source names the crate; empty otherwise.
    """
    match = TEST_MACROS_CRATE_PATH.search(source)
    if match is None:
        return []
    return [
        (
            f"{path}: names the unpublished {TEST_MACROS_CRATE} crate "
            f"({match.group()!r}); spell the scoped fixture lint allowance out "
            "with built-in attributes instead"
        )
    ]


def _step_source_violations(path: Path, source: str) -> list[str]:
    """
    Return the facade violations for one step-bearing source.

    Parameters
    ----------
    path : Path
        The source file the violations belong to.
    source : str
        The text of that file.

    Returns
    -------
    list[str]
        Human-readable violations; empty when the source is compliant.
    """
    violations = _reach_violations(path, source) + _alias_violations(path, source)
    if PRELUDE_IMPORT_PATH.search(source) is None:
        violations.append(
            f"{path}: writes scenario or step attributes without importing the "
            f"{FACADE_CRATE} prelude; use `use {ROOT_PREFIX}::prelude::*;`"
        )
    return violations


def source_violations(root: Path) -> list[str]:
    """
    Report every example source that cannot be copied into a consumer.

    Every source is checked for a reference to the unpublished test-macro
    crate. The facade rules that follow apply only to step-bearing sources.

    Parameters
    ----------
    root : Path
        The repository root.

    Returns
    -------
    list[str]
        Human-readable violations; empty when every source is compliant.
    """
    violations: list[str] = []
    inspected = 0
    for path in source_files(root):
        try:
            source = path.read_text(encoding="utf-8")
        except OSError as error:
            violations.append(f"{path}: could not be read: {error}")
            continue
        violations.extend(_test_macros_violations(path, source))
        if not is_in_scope(source):
            continue
        inspected += 1
        violations.extend(_step_source_violations(path, source))
    if inspected == 0:
        violations.append(
            "found no example source writing a scenario or step attribute; "
            "the source rule checked nothing"
        )
    return violations
