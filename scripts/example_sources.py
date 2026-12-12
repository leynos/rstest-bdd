#!/usr/bin/env python3
"""
Locate example crates and apply the source-side copyability rules.

The examples are the code users copy from, so a source may reach `rstest-bdd`
only through its prelude and may not name a crate that is not published. This
module owns the example inventory and those source rules; the command-line
checker owns the manifest half and the report.

* No example source names ``rstest_bdd_test_macros`` at all, whether or not it
  writes a scenario or step attribute. The examples keep their fixture bodies
  statement-shaped instead, so a copied source needs no unpublished allowance.
* Every example source that writes a scenario or step attribute imports the
  prelude, does not name the crate root, and names no macro crate. Reach is
  matched by path rather than by statement, so a qualified attribute such as
  ``#[rstest_bdd::given(...)]``, a raw ``rstest_bdd_macros::scenarios!(...)``
  call, and a path through a facade alias are caught alongside the ``use``
  forms they replace. Comments and string literals are blanked before matching,
  and a grouped use tree is judged member by member, so a commented import
  neither satisfies nor breaks a rule and a root-level member of a group is
  still reported.
"""

import re
from pathlib import Path

from rust_source_syntax import (
    code_only,
    crate_root_reach,
    facade_members,
    group_body,
    group_members,
    reaches_prelude,
)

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
    r"#\s*\[\s*(?:::)?\s*(?:[A-Za-z_][A-Za-z0-9_]*\s*::\s*)*"
    r"(?:scenarios|scenario|given|when|then)\b"
)
# A step attribute imported under another name, such as
# `use rstest_bdd::given as setup;` or `use rstest_bdd::{given as setup};`.
# The alias must be resolved before the scope check decides whether a source
# writes a step attribute. Matching a use-tree member keeps a same-named
# import from an unrelated crate out of the rule.
STEP_MEMBER_ALIAS = re.compile(
    r"^(?:scenarios|scenario|given|when|then)\s+as\s+([A-Za-z_][A-Za-z0-9_]*)\b"
)
# The function-like form of the bulk macro, which a source may invoke without
# writing an attribute. Such a source is subject to the source rule too.
SCENARIO_MACRO_INVOCATION = re.compile(r"\bscenarios\s*!")
PRELUDE_REMEDY = (
    f"an example reaches the facade through `use {ROOT_PREFIX}::prelude::*;` alone"
)
# Any mention of the macro crate: an import, a qualified attribute, or a raw
# path into a function-like macro such as `rstest_bdd_macros::scenarios!(...)`.
MACROS_CRATE_PATH = re.compile(rf"\b{ROOT_PREFIX}_macros\b")
# The unpublished test-scaffolding crate, which no copyable example may name.
TEST_MACROS_CRATE_PATH = re.compile(rf"\b{ROOT_PREFIX}_test_macros\b")
# A facade import that gives the crate another name, such as
# `use rstest_bdd as bdd;`, including the same declaration inside a grouped
# use tree. The path rule cannot see this form: `bdd::when` reaches the crate
# root without ever spelling `rstest_bdd::`.
FACADE_ALIAS_IMPORT = re.compile(rf"\b{ROOT_PREFIX}\s+as\s+([A-Za-z_][A-Za-z0-9_]*)\b")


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

    A file qualifies by writing an attribute the facade provides, invoking the
    ``scenarios!`` macro, or naming the macro crate at all. The last part
    matters: without it, a file whose only reach past the facade is a
    macro-crate import would escape the rule that exists to catch exactly that.

    Parameters
    ----------
    source : str
        The text of one Rust source file.

    Returns
    -------
    bool
        ``True`` when the scenario-import rule applies to the file.
    """
    return _is_in_scope_code(code_only(source))


def _is_in_scope_code(code: str) -> bool:
    """Return whether blanked source *code* is subject to the source rule."""
    return any((
        _writes_step_attribute(code),
        _invokes_scenario_macro(code),
        MACROS_CRATE_PATH.search(code) is not None,
    ))


def _writes_step_attribute(code: str) -> bool:
    """Return whether *code* writes a step attribute under any bound name."""
    if STEP_ATTRIBUTE_PATH.search(code) is not None:
        return True
    return any(
        re.search(rf"#\s*\[\s*(?:::)?\s*{re.escape(alias)}\b", code) is not None
        for alias in _imported_step_aliases(code)
    )


def _invokes_scenario_macro(code: str) -> bool:
    """Return whether *code* invokes the bulk macro under any bound name."""
    if SCENARIO_MACRO_INVOCATION.search(code) is not None:
        return True
    return any(
        re.search(rf"\b{re.escape(alias)}\s*!", code) is not None
        for alias in _imported_step_aliases(code)
    )


def _imported_step_aliases(code: str) -> set[str]:
    """Return every local name a step attribute is imported under."""
    prefixes = {ROOT_PREFIX}
    prefixes.update(match.group(1) for match in FACADE_ALIAS_IMPORT.finditer(code))
    aliases: set[str] = set()
    for prefix in prefixes:
        for member in facade_members(code, prefix):
            aliases.update(_step_aliases_in(member))
    return aliases


def _step_aliases_in(text: str) -> set[str]:
    """Return the step aliases declared by one use-tree member."""
    text = text.strip()
    if text.startswith("prelude"):
        rest = text[len("prelude") :].lstrip()
        if not rest.startswith("::"):
            return set()
        text = rest[2:].lstrip()
    if text.startswith("{"):
        body = group_body(text)
        if body is None:
            return set()
        return {
            alias
            for member in group_members(body)
            for alias in _step_aliases_in(member)
        }
    match = STEP_MEMBER_ALIAS.match(text)
    return {match.group(1)} if match is not None else set()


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


def _reach_violations(path: Path, code: str) -> list[str]:
    """
    Report every way *code* reaches the facade outside the prelude.

    Parameters
    ----------
    path : Path
        The source file the violations belong to.
    code : str
        The source text with comments and literals already blanked.

    Returns
    -------
    list[str]
        One violation per distinct form the source uses; empty when it stays
        inside the prelude.
    """
    violations: list[str] = []
    macros = MACROS_CRATE_PATH.search(code)
    if macros is not None:
        violations.append(
            f"{path}: names the macro crate directly ({macros.group()!r}); "
            f"import the attributes from the {FACADE_CRATE} facade instead"
        )
    crate_root = crate_root_reach(code, ROOT_PREFIX)
    if crate_root is not None:
        violations.append(
            f"{path}: reaches the {FACADE_CRATE} crate root "
            f"({crate_root!r}); {PRELUDE_REMEDY}"
        )
    return violations


def _alias_violations(path: Path, code: str) -> list[str]:
    """
    Report every facade alias *code* declares, and every use of one.

    Parameters
    ----------
    path : Path
        The source file the violations belong to.
    code : str
        The source text with comments and literals already blanked.

    Returns
    -------
    list[str]
        One violation for each facade import that renames the crate, plus one
        for each path written through such an alias; empty when the source
        names no alias.
    """
    violations: list[str] = []
    for match in FACADE_ALIAS_IMPORT.finditer(code):
        alias = match.group(1)
        violations.append(
            f"{path}: imports the {FACADE_CRATE} facade as `{alias}`; {PRELUDE_REMEDY}"
        )
        violations.extend(_alias_use_violations(path, alias, code))
    return violations


def _alias_use_violations(path: Path, alias: str, code: str) -> list[str]:
    """
    Report a path into the facade written through *alias*, if there is one.

    Parameters
    ----------
    path : Path
        The source file the violation belongs to.
    alias : str
        The local name the source gave the facade crate.
    code : str
        The source text with comments and literals already blanked.

    Returns
    -------
    list[str]
        One violation when the alias is used as a path prefix, as in
        ``#[bdd::when(...)]``; empty when it is declared and never used.
    """
    if re.search(rf"\b{re.escape(alias)}::", code) is None:
        return []
    return [
        (
            f"{path}: reaches the {FACADE_CRATE} facade through the alias "
            f"`{alias}`; {PRELUDE_REMEDY}"
        )
    ]


def _test_macros_violations(path: Path, code: str) -> list[str]:
    """
    Report a source that names the unpublished test-macro crate.

    Parameters
    ----------
    path : Path
        The source file the violation belongs to.
    code : str
        The source text with comments and literals already blanked.

    Returns
    -------
    list[str]
        One violation when the source names the crate; empty otherwise.
    """
    match = TEST_MACROS_CRATE_PATH.search(code)
    if match is None:
        return []
    return [
        (
            f"{path}: names the unpublished {TEST_MACROS_CRATE} crate "
            f"({match.group()!r}); remove the dependency and keep fixture "
            "bodies statement-shaped instead"
        )
    ]


def _step_source_violations(path: Path, code: str) -> list[str]:
    """
    Return the facade violations for one step-bearing source.

    Parameters
    ----------
    path : Path
        The source file the violations belong to.
    code : str
        The source text with comments and literals already blanked.

    Returns
    -------
    list[str]
        Human-readable violations; empty when the source is compliant.
    """
    violations = _reach_violations(path, code) + _alias_violations(path, code)
    if not reaches_prelude(code, ROOT_PREFIX):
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
        code = code_only(source)
        violations.extend(_test_macros_violations(path, code))
        if not _is_in_scope_code(code):
            continue
        inspected += 1
        violations.extend(_step_source_violations(path, code))
    if inspected == 0:
        violations.append(
            "found no example source writing a scenario or step attribute; "
            "the source rule checked nothing"
        )
    return violations
