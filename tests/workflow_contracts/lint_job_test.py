"""Hold the lint and type check in their own hosted, required job.

``make lint`` and ``make typecheck`` build the workspace under Clippy, rustdoc,
the Whitaker Dylint driver and ``cargo check``, so they run in ``lint`` on
GitHub-hosted compute, beside the paid ``build-test`` lanes rather than inside
them. The contracts keep that arrangement honest: the job starts as soon as the
classifier reports, runs both targets with nothing that could excuse a
failure, and publishes one stable context name whichever way the classifier
decides. A failure in either step fails that context, which is the one the
ruleset requires.

Run with:

    pytest tests/workflow_contracts/lint_job_test.py
"""

import re
import shutil
import subprocess  # ruff: ignore[suspicious-subprocess-import] - runs the job's own trusted key script under a stub environment.
import typing as typ

from workflow_support import job as _job
from workflow_support import steps as _steps

if typ.TYPE_CHECKING:
    from pathlib import Path

_LINT = "make lint"
_TYPECHECK = "make typecheck"
_REAL = "lint"
_SHIM = "lint-config-only"
_SHELL_LEXEME = re.compile(
    r"""(?P<quote>'(?:[^']*)'|"(?:\\.|[^"\\])*")"""
    r"""|(?<![^\s;&|()<>])#[^\n]*"""
    r"""|(?P<op>(?<!<)<<-?[ \t]*(?:'[^']*'|"[^"]*"|[^\s;&|()<>]+))"""
)
_FORBIDDEN_COMMAND = re.compile(
    r"(?m)(?:^|[;&|()\n])[ \t]*"
    r"(?:(?:if|then|elif|else|do|while|until|!|[A-Za-z_]\w*=[^\s;&|()<>]*)[ \t]+)*"
    r"make[ \t]+(lint|typecheck)(?=$|[\s;&|()<>])"
)


def _without_heredoc_bodies(script: str) -> str:
    """Blank heredoc bodies so their text is not mistaken for commands."""
    out: list[str] = []
    pending: list[tuple[str, bool]] = []
    for line in script.splitlines(keepends=True):
        if pending:
            delimiter, strip_tabs = pending[0]
            content = line.rstrip("\r\n")
            if (content.lstrip("\t") if strip_tabs else content) == delimiter:
                pending.pop(0)
            out.append("\n" if line.endswith("\n") else "")
            continue
        out.append(line)
        for match in _SHELL_LEXEME.finditer(line):
            if opener := match.group("op"):
                word = opener.split("<<", 1)[1].lstrip("-\t ").strip("'\"")
                pending.append((word, opener.startswith("<<-")))
    return "".join(out)


def _replace_lexeme(match: re.Match[str]) -> str:
    """Blank comments and heredoc operators, keeping quoted commands."""
    quote = match.group("quote")
    if quote is None:
        return ""
    return quote[1:-1] if quote[1:-1] in {"make", "lint", "typecheck"} else "_"


def _direct_make_commands(script: str) -> list[str]:
    """Return forbidden ``make`` commands starting a command in *script*."""
    text = _without_heredoc_bodies(script).replace("\\\r\n", "").replace("\\\n", "")
    text = _SHELL_LEXEME.sub(_replace_lexeme, text)
    return [f"make {target}" for target in _FORBIDDEN_COMMAND.findall(text)]


def _commands(job_name: str) -> list[str]:
    """Return each command step's stripped ``run`` script in step order."""
    return [
        str(step["run"]).strip()
        for step in _steps(_job("ci.yml", job_name))
        if "run" in step
    ]


def _step_running(job_name: str, command: str) -> dict[str, typ.Any]:
    """Return the one step of a job whose whole command is ``command``."""
    found = [
        step
        for step in _steps(_job("ci.yml", job_name))
        if str(step.get("run", "")).strip() == command
    ]
    assert len(found) == 1, f"{job_name} must run {command!r} exactly once: {found}"
    return found[0]


def test_both_checks_leave_the_paid_job() -> None:
    """Keep the paid lane free of the lint, the type check and Whitaker."""
    for step in _steps(_job("ci.yml", "build-test")):
        found = _direct_make_commands(str(step.get("run", "")))
        assert not found, (
            f"build-test step {step.get('name')!r} must not invoke "
            f"{', '.join(found)}; the lint job owns it"
        )
    assert not any(
        "whitaker" in str(step.get("uses", "")).lower()
        or "whitaker" in str(step.get("name", "")).lower()
        for step in _steps(_job("ci.yml", "build-test"))
    ), "build-test must not install or cache Whitaker; the lint job owns it"


def test_both_checks_run_in_the_hosted_job_with_no_excuse() -> None:
    """Run each target as a step's whole command, unconditioned and untolerated."""
    for command in (_LINT, _TYPECHECK):
        step = _step_running(_REAL, command)
        assert "if" not in step, f"{command!r} must carry no condition"
        assert "continue-on-error" not in step, f"{command!r} must not tolerate failure"
    job = _job("ci.yml", _REAL)
    assert "continue-on-error" not in job, "the job must not tolerate failure"


def test_the_type_check_follows_the_lint() -> None:
    """Keep the type check after the lint, whose check-mode build it can share."""
    commands = _commands(_REAL)
    assert commands.index(_LINT) < commands.index(_TYPECHECK), (
        "the type check's Cargo half can reuse the lint's check-mode build"
    )


def test_the_public_api_steps_follow_the_type_check() -> None:
    """Install the pinned tool and run the surface gate in the hosted job."""
    names = [str(step.get("name")) for step in _steps(_job("ci.yml", _REAL))]
    for name in ("Install cargo-public-api", "Public API surface"):
        assert name in names, f"the lint job must have the {name!r} step"
    assert names.index("Type check") < names.index("Install cargo-public-api"), (
        "the public-API install must follow the type check"
    )
    assert names.index("Install cargo-public-api") < names.index(
        "Public API surface"
    ), "the surface gate must follow the tool installation"
    surface = _named(_REAL, "Public API surface")
    assert str(surface.get("run", "")).strip() == "make public-api", (
        "the surface step must run the make target as its whole command"
    )
    assert "if" not in surface, "the surface gate must run on every non-config run"
    install = " ".join(
        str(_named(_REAL, "Install cargo-public-api").get("run", ""))
        .replace("\\\n", " ")
        .split()
    )
    expected = (
        (
            "cargo install cargo-public-api --version "
            '"${CARGO_PUBLIC_API_VERSION}" --locked'
        ),
        'if [[ "$installed" != "$CARGO_PUBLIC_API_VERSION" ]]; then',
        '| grep -Fx "$CARGO_PUBLIC_API_VERSION"',
    )
    missing = [fragment for fragment in expected if fragment not in install]
    assert not missing, (
        f"the install step must install the pinned locked tool; missing {missing}"
    )


def test_the_job_is_hosted_and_does_not_wait_for_the_paid_build() -> None:
    """Start in parallel as soon as the classifier allows."""
    job = _job("ci.yml", _REAL)
    assert job["runs-on"] == "ubuntu-24.04", job["runs-on"]
    assert job["needs"] == "changes", (
        "lint may wait for the classifier and for nothing else"
    )


def test_the_job_and_its_shim_split_on_the_classifier() -> None:
    """Publish one name whichever way the classifier decides."""
    real = _job("ci.yml", _REAL)
    shim = _job("ci.yml", _SHIM)
    assert real["name"] == shim["name"] == _REAL, (real["name"], shim["name"])
    real_if = " ".join(str(real["if"]).split())
    shim_if = " ".join(str(shim["if"]).split())
    assert real_if == (
        "${{ !cancelled() && needs.changes.outputs.config-only != 'true' }}"
    ), f"the job must run on the classifier's other side: {real_if}"
    assert shim_if == (
        "${{ !cancelled() && needs.changes.outputs.config-only == 'true' }}"
    ), f"the shim must run on the classifier's side: {shim_if}"
    assert shim["needs"] == "changes", "the shim must wait for the classifier"


#: The cache families: restore step id, label, and key environment variable.
_CACHES = (
    ("cargo-registry", "Cargo registry", "LINT_CARGO_CACHE_KEY"),
    ("whitaker-suite", "Whitaker suite", "LINT_WHITAKER_CACHE_KEY"),
)


def _named(job_name: str, name: str) -> dict[str, typ.Any]:
    """Return the one step of a job called ``name``."""
    found = [s for s in _steps(_job("ci.yml", job_name)) if s.get("name") == name]
    assert len(found) == 1, f"{job_name} must have one {name!r} step: {found}"
    return found[0]


def _key(step: dict[str, typ.Any]) -> str:
    """Return the ``key`` input of a cache step."""
    return str(typ.cast("dict[str, object]", step["with"])["key"])


def test_each_cache_is_restored_on_every_run_and_before_its_consumer() -> None:
    """Restore both caches unconditionally, ahead of the steps that use them."""
    names = [str(s.get("name")) for s in _steps(_job("ci.yml", _REAL))]
    for cache_id, label, key_name in _CACHES:
        restore_name = f"Restore {label}"
        restore = _named(_REAL, restore_name)
        assert _key(restore) == f"${{{{ env.{key_name} }}}}", (
            f"{restore_name} must read its own {key_name}: {_key(restore)}"
        )
        assert restore.get("id") == cache_id, f"{restore_name} must expose its hit"
        assert "if" not in restore, f"{restore_name} must run on every run"
        assert str(restore["uses"]).startswith("actions/cache/restore@"), (
            f"{restore_name} must only restore"
        )
    assert names.index("Restore Whitaker suite") < names.index("Install Whitaker"), (
        "the Whitaker suite must be restored before it is installed"
    )
    assert names.index("Restore Cargo registry") < names.index("Lint"), (
        "the Cargo registry must be restored before the lint uses it"
    )


def _conjuncts(guard: str) -> list[str]:
    """Split a step guard into its operands, refusing any disjunction.

    Parameters
    ----------
    guard : str
        The step's ``if`` expression, with whitespace folded.

    Returns
    -------
    list[str]
        The operands of a guard that only joins them with ``&&``.

    Raises
    ------
    ValueError
        If the guard joins operands with ``||``.
    """
    if "||" in guard:
        message = f"a cache save guard must conjoin its operands, not disjoin: {guard}"
        raise ValueError(message)
    return [operand.strip() for operand in guard.split("&&")]


def test_a_disjunctive_save_guard_is_refused() -> None:
    """Refuse an ``||`` guard and split an ``&&`` one."""
    assert _conjuncts("a == 'x' && b != 'y'") == ["a == 'x'", "b != 'y'"], (
        "an && guard splits into its operands"
    )
    try:
        _conjuncts("a == 'x' || b != 'y'")
    except ValueError:
        return
    message = "a guard joined with || must be refused"
    raise AssertionError(message)


def test_each_cache_is_saved_only_by_trunk_and_only_after_a_miss() -> None:
    """Let a push to main write each key once, and a pull request write nothing."""
    for cache_id, label, key_name in _CACHES:
        restore_name, save_name = f"Restore {label}", f"Save {label}"
        restore = _named(_REAL, restore_name)
        save = _named(_REAL, save_name)
        expected = f"${{{{ env.{key_name} }}}}"
        assert _key(restore) == expected, (
            f"{restore_name} must read its own {key_name}: {_key(restore)}"
        )
        assert _key(save) == expected, (
            f"{save_name} must write its own {key_name}: {_key(save)}"
        )
        assert str(save["uses"]).startswith("actions/cache/save@"), save_name
        guard = " ".join(str(save.get("if", "")).split())
        assert _conjuncts(guard) == [
            "github.event_name == 'push'",
            "github.ref == 'refs/heads/main'",
            f"steps.{cache_id}.outputs.cache-hit != 'true'",
        ], f"{save_name} must be exactly a push to main after a miss: {guard}"


def _computed_keys(tmp_path: Path, hashes: dict[str, str]) -> dict[str, str]:
    """Run the job's "Compute cache keys" script and return what it exports.

    Parameters
    ----------
    tmp_path : Path
        A scratch directory that holds the toolchain file and ``GITHUB_ENV``.
    hashes : dict[str, str]
        The ``LOCKFILE_HASH`` and ``DYLINT_HASH`` values to hand the script.

    Returns
    -------
    dict[str, str]
        The ``NAME=value`` lines the script appended to ``GITHUB_ENV``.
    """
    script = str(_named(_REAL, "Compute cache keys")["run"])
    (tmp_path / "rust-toolchain.toml").write_text(
        '[toolchain]\nchannel = "nightly-2026-05-28"\n', encoding="utf-8"
    )
    github_env = tmp_path / "github_env"
    github_env.touch()
    bash = shutil.which("bash")
    assert bash is not None, "bash must be available to run the key script"
    environment = {
        "PATH": "/usr/bin:/bin",
        "GITHUB_ENV": str(github_env),
        "RUNNER_OS": "Linux",
        "RUNNER_ARCH": "X64",
        "RUNNER_ENVIRONMENT_NAME": "github-hosted",
        "WHITAKER_INSTALLER_VERSION": "0.2.12",
        **hashes,
    }
    result = subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - the job's own script, fixed arguments.
        [bash, "-c", script],
        cwd=tmp_path,
        env=environment,
        capture_output=True,
        text=True,
        check=False,
    )
    assert result.returncode == 0, result.stdout + result.stderr
    return dict(
        line.split("=", 1)
        for line in github_env.read_text(encoding="utf-8").splitlines()
    )


def test_cache_keys_carry_scope_toolchain_and_content_hashes(tmp_path: Path) -> None:
    """Scope each key by runner, toolchain, lock hash and installer inputs."""
    keys = _computed_keys(
        tmp_path, {"LOCKFILE_HASH": "lock123", "DYLINT_HASH": "dyl456"}
    )
    cargo = keys["LINT_CARGO_CACHE_KEY"]
    prefix = keys["LINT_CARGO_CACHE_RESTORE_PREFIX"]
    whitaker = keys["LINT_WHITAKER_CACHE_KEY"]
    scope = "Linux-X64-github-hosted"
    for name, key in (("cargo", cargo), ("whitaker", whitaker)):
        assert key.startswith("lint-"), f"the {name} key must start with lint-: {key}"
        assert scope in key, f"the {name} key must carry the hosted scope: {key}"
    assert "nightly-2026-05-28" in cargo, (
        f"the cargo key must name the toolchain: {cargo}"
    )
    assert cargo.endswith("lock123"), (
        f"the cargo key must end in the lock hash: {cargo}"
    )
    assert cargo.startswith(prefix), f"the restore prefix must prefix the key: {cargo}"
    assert not prefix.endswith("lock123"), (
        f"the restore prefix must omit the hash: {prefix}"
    )
    assert "0.2.12" in whitaker, f"the whitaker key must name the installer: {whitaker}"
    assert whitaker.endswith("dyl456"), (
        f"the whitaker key must end in the dylint hash: {whitaker}"
    )


def test_a_changed_hash_changes_only_its_own_key(tmp_path: Path) -> None:
    """Let the lock hash move the cargo key and the dylint hash move the suite key."""
    for name in ("a", "b"):
        (tmp_path / name).mkdir()
    first = _computed_keys(tmp_path / "a", {"LOCKFILE_HASH": "l1", "DYLINT_HASH": "d1"})
    second = _computed_keys(
        tmp_path / "b", {"LOCKFILE_HASH": "l2", "DYLINT_HASH": "d1"}
    )
    assert first["LINT_CARGO_CACHE_KEY"] != second["LINT_CARGO_CACHE_KEY"], (
        "a new lock hash must change the cargo key"
    )
    assert first["LINT_WHITAKER_CACHE_KEY"] == second["LINT_WHITAKER_CACHE_KEY"], (
        "a lock hash change must leave the whitaker key alone"
    )


def test_paid_job_command_matcher_handles_shell_heredocs() -> None:
    """Heredoc bodies and comments never hide or invent forbidden targets."""
    repeated = "cat <<'EOF'\nfirst\nEOF\nmake lint\ncat <<'EOF'\nsecond\nEOF"
    comment = "# cat <<EOF\nmake typecheck\ncat <<EOF\ndiagnostic\nEOF"
    for script, expected in ((repeated, [_LINT]), (comment, [_TYPECHECK])):
        assert _direct_make_commands(script) == expected, script
    assert not _direct_make_commands("cat <<'EOF'\nmake lint\nEOF"), "body"
    assert not _direct_make_commands('"echo" make lint'), "quoted echo"
