"""Contract test for the development build standard (rust-build-defaults).

The Concordat ``rust-build-defaults`` rule needs the parallel ``rustc`` frontend
as a default on every target and the ``mold`` linker as a Linux default in
``.cargo/config.toml``, and needs every gate recipe that assigns ``RUSTFLAGS``
in the ``Makefile`` to restate both, because an assigned ``RUSTFLAGS`` replaces
every ``rustflags`` source. The Whitaker route is the
exception: its installer-managed toolchain must not inherit the flag.

Run via ``make test-workflow-contracts``.
"""

import os
import re
import subprocess  # ruff: ignore[suspicious-subprocess-import] - dry-runs this repository's own Makefile.
import tomllib
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
LINKER_FLAG = "-Clink-arg=-fuse-ld=mold"
THREADS_FLAG = "-Zthreads=8"
LINUX_TABLE = 'cfg(target_os = "linux")'

#: Every Cargo invocation each gate target prints under ``make -n``, in order:
#: the leading subcommand words. ``test`` builds the binaries, then runs the
#: workspace suite (nextest when installed, otherwise ``cargo test``), the
#: doctests, and the no-default-features leg; ``typecheck`` runs ``cargo check``.
EXPECTED_INVOCATIONS = {
    "test": [
        "build",
        # The preparation before each pass, then the pass itself.
        "nextest run",
        "test",
        "nextest run",
        "test",
        "test --doc",
        "nextest run",
        "test",
        "nextest run",
        "test",
    ],
    "typecheck": ["check"],
}
#: Every Cargo call that builds, checks or tests, whether or not it assigns
#: ``RUSTFLAGS``; packaging and metadata calls are not gate builds.
ANY_CARGO = re.compile(
    r"\S*cargo\s+(?P<sub>nextest run|test --doc|build|check|clippy|test|run|doc)\b"
)
ASSIGNED_CARGO = re.compile(
    r'RUSTFLAGS="(?P<flags>[^"]*)"\s+\S*cargo\s+(?P<sub>nextest run|test --doc|\w+)'
)


def test_parallel_frontend_is_a_default_on_every_target() -> None:
    """Every ``rustflags`` source carries the frontend flag; Cargo never merges."""
    config = tomllib.loads((ROOT / ".cargo" / "config.toml").read_text("utf-8"))
    sources = {
        "[build]": config.get("build", {}).get("rustflags", []),
        f"[target.{LINUX_TABLE}]": config
        .get("target", {})
        .get(LINUX_TABLE, {})
        .get("rustflags", []),
    }
    missing = sorted(
        name for name, flags in sources.items() if THREADS_FLAG not in flags
    )
    assert not missing, f"these rustflags sources lack {THREADS_FLAG}: {missing}"


def test_linker_is_a_linux_only_default() -> None:
    """The linker flag lives in the Linux table and in no platform-wide source."""
    config = tomllib.loads((ROOT / ".cargo" / "config.toml").read_text("utf-8"))
    targets = config.get("target", {})
    linux = targets.get(LINUX_TABLE, {})
    assert LINKER_FLAG in linux.get("rustflags", []), (
        "the Linux table must select the mold linker"
    )
    elsewhere = sorted(
        key
        for key, table in targets.items()
        if key != LINUX_TABLE and LINKER_FLAG in table.get("rustflags", [])
    )
    assert not elsewhere, (
        f"the mold linker ships for Linux only, but these tables name it: {elsewhere}"
    )
    build = config.get("build", {}).get("rustflags", [])
    assert LINKER_FLAG not in build, (
        "the mold linker ships for Linux only, so [build] must not name it"
    )


def _recipe(makefile: str, target: str) -> str:
    """Return the text of one Makefile target's recipe.

    A target-specific variable assignment shares the ``target:`` prefix with
    the rule it configures, so the pattern skips one before matching the rule
    line. The receipt path ``test`` exports is such an assignment.

    Returns
    -------
    str
        The recipe text that follows the rule line.
    """
    not_a_variable = (
        r"(?![ \t]*(?:export[ \t]+)?[A-Za-z_][A-Za-z0-9_]*[ \t]*"
        r"(?:::=|::=|:=|\?=|\+=|!=|=))"
    )
    pattern = (
        rf"^{re.escape(target)}:{not_a_variable}[^\n]*\n"
        rf"((?:\t[^\n]*\n|\n(?=\t))*)"
    )
    match = re.search(pattern, makefile, re.MULTILINE)
    assert match, f"the Makefile must define {target}"
    return match.group(1)


def test_gate_recipes_restate_the_linker_flag() -> None:
    """The test and typecheck recipes add the standard flags to RUSTFLAGS."""
    makefile = (ROOT / "Makefile").read_text("utf-8")
    assert (
        f"STANDARD_RUSTFLAGS := $(STANDARD_THREADS_FLAG) "
        f"$(if $(filter Linux,$(BUILD_HOST_OS)),{LINKER_FLAG})"
    ) in makefile, "STANDARD_RUSTFLAGS must carry the mold linker on Linux only"
    assert f"STANDARD_THREADS_FLAG ?= {THREADS_FLAG}" in makefile, (
        "the parallel frontend must be on for every host"
    )
    restated = 'RUSTFLAGS="$(RUST_FLAGS) $(STANDARD_RUSTFLAGS)"'
    for target in ("test", "typecheck"):
        recipe = _recipe(makefile, target)
        assert restated in recipe, f"{target} must restate the linker flag"
        assert 'RUSTFLAGS="$(RUST_FLAGS)"' not in recipe, f"{target} must not drop it"


def test_whitaker_route_takes_no_development_flags() -> None:
    """The Whitaker recipe assigns plain warnings only."""
    recipe = _recipe((ROOT / "Makefile").read_text("utf-8"), "lint-whitaker")
    assert "STANDARD_RUSTFLAGS" not in recipe, (
        "the Whitaker route must not inherit the mold linker"
    )


#: The exact command `make lint-whitaker` must run: warnings denied, the
#: aggregated suite named, the workspace selection taken from CARGO_FLAGS, and
#: `--ignore-rust-version` so the suite's older pinned nightly can lint a crate
#: whose declared MSRV is newer.
LINT_WHITAKER_RECIPE = (
    'RUSTFLAGS="$(RUST_FLAGS)" $(WHITAKER) --lib whitaker_suite'
    " -- $(CARGO_FLAGS) --ignore-rust-version"
)


def test_whitaker_route_lints_the_workspace_by_suite_name() -> None:
    """The gate checks this repository, with warnings denied, by suite name.

    ``--all`` loads every library the installed tree happens to hold, which
    ties the lint set to installer bookkeeping rather than this repository's
    intent; naming the aggregated suite keeps it fixed (ADR-0013). The
    workspace selection and warning policy still come from the gate's own
    variables, so the route checks this repository rather than a fixture.
    """
    makefile = (ROOT / "Makefile").read_text("utf-8")
    recipe = _recipe(makefile, "lint-whitaker")

    assert recipe.strip() == LINT_WHITAKER_RECIPE, (
        "the Whitaker route must deny warnings, name the aggregated suite, and "
        "lint the selection CARGO_FLAGS names"
    )
    assert "CARGO_FLAGS ?= --workspace --all-targets --all-features" in makefile, (
        "the Whitaker route's default selection must cover the workspace"
    )
    assert "RUST_FLAGS ?= -D warnings" in makefile, (
        "the Whitaker route must keep warnings denied by default"
    )


def test_make_lint_runs_the_whitaker_route() -> None:
    """Dropping this call would remove the suite from the merge gate."""
    recipe = _recipe((ROOT / "Makefile").read_text("utf-8"), "lint")

    assert "$(MAKE) lint-whitaker" in recipe, "make lint must run the Whitaker route"


def test_recipe_reader_stops_at_the_next_target() -> None:
    """An emptied rule must not borrow a later target's recipe.

    The reader must end at the first line that is not tab-indented. Otherwise
    a ``lint-whitaker`` rule someone emptied would appear to name the suite
    because a later target does.
    """
    makefile = "\n".join([
        "lint-whitaker: ## A rule someone emptied by mistake",
        "",
        "lint-python: ## A later target that does invoke the suite",
        "\t$(WHITAKER) --lib whitaker_suite -- $(CARGO_FLAGS)",
        "",
    ])

    recipe = _recipe(makefile, "lint-whitaker")

    assert not recipe.strip(), recipe


def _dry_run(target: str, host_os: str) -> str:
    """Return what ``make -n`` prints for a gate target on a controlled host."""
    return subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - a fixed Make invocation.
        ["make", "--dry-run", target, f"BUILD_HOST_OS={host_os}"],  # ruff: ignore[start-process-with-partial-path] - make is resolved from PATH.
        cwd=ROOT,
        env=os.environ.copy(),
        capture_output=True,
        check=True,
        text=True,
    ).stdout


@pytest.mark.parametrize("target", sorted(EXPECTED_INVOCATIONS))
@pytest.mark.parametrize(
    ("host_os", "expects_linker"),
    [("Linux", True), ("Darwin", False), ("Windows_NT", False)],
)
def test_every_cargo_invocation_in_a_gate_target_restates_the_flags(
    target: str, host_os: str, *, expects_linker: bool
) -> None:
    """Each Cargo call assigns the warnings, the frontend and, on Linux, the linker.

    The host is controlled through ``BUILD_HOST_OS``, so both branches of
    ``STANDARD_RUSTFLAGS`` run on any machine. The enumeration is exact, so a
    new Cargo call that forgets the assignment, or a dropped one, is noticed.
    """
    output = _dry_run(target, host_os)
    calls = [match["sub"] for match in ANY_CARGO.finditer(output)]
    assert calls == EXPECTED_INVOCATIONS[target], (
        f"make {target} on {host_os} runs an unexpected set of Cargo calls: {calls}"
    )
    found = ASSIGNED_CARGO.findall(output)
    assert [sub for _, sub in found] == calls, (
        f"make {target} on {host_os} must assign RUSTFLAGS on every Cargo call"
    )
    expected = ["-D", "warnings", THREADS_FLAG] + (
        [LINKER_FLAG] if expects_linker else []
    )
    for flags, sub in found:
        assert flags.split() == expected, (
            f"make {target} on {host_os}: `cargo {sub}` must assign exactly {expected}"
        )
