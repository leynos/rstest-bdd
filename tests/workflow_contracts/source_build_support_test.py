"""Contract tests for the workflow source-build exception list.

The detector is deliberately conservative: it scans each executable line for
an adjacent ``cargo install`` and exempts only the exact reviewed command.
It also rejects assignments to the tool-version pin, in run text or step
``env`` entries. These tests pin that behaviour at the public boundary rather
than any internal tokenizer, so the negative controls stay true to what the
gate promises.
"""

from source_build_support import (
    SOURCE_BUILD_EXCEPTIONS,
    executable_lines,
    is_exception,
    source_build_violations,
)
from workflow_queries import workflow_names
from workflow_support import ROOT

APPROVED = " ".join(SOURCE_BUILD_EXCEPTIONS[0][0])


def test_the_reviewed_exception_is_not_a_violation() -> None:
    """The exact pinned install the gate uses is permitted."""
    assert not source_build_violations(APPROVED), (
        "the reviewed cargo-public-api install must pass"
    )
    assert is_exception(APPROVED), "the approved line must be recognized"


def test_an_approved_install_with_extra_arguments_is_rejected() -> None:
    """Appending another package to the approved command is not exempt."""
    assert source_build_violations(f"{APPROVED} another-tool"), (
        "only the exact reviewed invocation is exempt"
    )


def test_an_unpinned_or_foreign_install_is_a_violation() -> None:
    """Every other source build is still rejected."""
    violations = source_build_violations(
        "cargo install cargo-public-api --version 0.53.0\n"
        "cargo install some-other-tool --locked\n"
    )
    assert violations == [
        "cargo install cargo-public-api --version 0.53.0",
        "cargo install some-other-tool --locked",
    ], "only the exact reviewed command is exempt"


def test_spacing_and_toolchain_selectors_are_still_source_builds() -> None:
    """A differently spelled install must not slip past the closed policy."""
    for line in (
        "cargo  install some-other-tool",
        "cargo +nightly install some-other-tool",
        "cargo\tinstall some-other-tool",
    ):
        assert source_build_violations(line) == [" ".join(line.split())], (
            f"variable spacing/toolchain must still be caught: {line!r}"
        )


def test_global_options_and_binstall_are_handled() -> None:
    """Global options are still source builds; `cargo binstall` is not."""
    for line in (
        "cargo --locked install some-other-tool",
        "cargo -q install some-other-tool",
        "cargo --color never install some-other-tool",
        "cargo --config cfg.toml install some-other-tool",
        "cargo --config='a = 1' install some-other-tool",
    ):
        assert source_build_violations(line), f"must be caught: {line!r}"
    assert not source_build_violations("cargo binstall some-tool"), (
        "binstall is not a source build"
    )


def test_environment_prefixes_do_not_hide_an_install() -> None:
    """`env` and `NAME=value` prefixes still expose the install."""
    for line in (
        "env CARGO_NET_OFFLINE=false cargo install other",
        "CARGO_NET_OFFLINE=false cargo install other",
    ):
        assert source_build_violations(line), f"prefix must not hide it: {line!r}"


def test_an_assignment_ended_by_an_operator_is_not_a_prefix() -> None:
    """A `;` completes the assignment before the install runs."""
    for line in (
        (
            "CARGO_PUBLIC_API_VERSION=0.54.0; cargo install cargo-public-api"
            ' --version "${CARGO_PUBLIC_API_VERSION}" --locked'
        ),
        "CARGO_NET_OFFLINE=false && cargo install other",
        "CARGO_NET_OFFLINE=false | cargo install other",
    ):
        assert source_build_violations(line), f"operator must not hide it: {line!r}"


def test_a_plain_prefix_on_the_approved_install_is_still_exempt() -> None:
    """A whitespace-separated prefix leaves the reviewed command intact."""
    for line in (f"env {APPROVED}", f"CARGO_NET_OFFLINE=false {APPROVED}"):
        assert not source_build_violations(line), (
            f"a plain environment prefix must stay exempt: {line!r}"
        )


def test_operators_and_wrappers_do_not_hide_an_install() -> None:
    """An attached operator or a `bash -c` payload still names the install."""
    for line in (
        "true;cargo install other",
        "true && cargo install other",
        "bash -c 'cargo install other'",
    ):
        assert source_build_violations(line), f"wrapper must not hide it: {line!r}"


def test_a_whole_line_comment_is_not_a_source_build() -> None:
    """A comment line mentioning `cargo install` is ignored."""
    assert not source_build_violations("# replace cargo install with a binary"), (
        "a whole-line comment is not executable"
    )


def test_a_literal_hash_inside_a_word_is_not_a_comment() -> None:
    """`ready#tag` keeps its hash, so a following install is still seen."""
    assert source_build_violations("echo ready#tag; cargo install other"), (
        "a hash inside a word does not start a comment"
    )


def test_a_continuation_inside_an_install_token_still_names_the_install() -> None:
    """A token split across lines joins without a space, as the shell sees it."""
    script = "cargo ins\\\ntall some-other-tool\n"
    assert executable_lines(script) == ["cargo install some-other-tool"], (
        "a continuation must not insert whitespace inside the joined token"
    )
    assert source_build_violations(script) == ["cargo install some-other-tool"], (
        "the split install command must still be reported"
    )


def test_a_continuation_preserves_the_next_lines_leading_whitespace() -> None:
    """Joining keeps the space a continuation line starts with."""
    script = "cargo\\\n install some-other-tool\n"
    assert executable_lines(script) == ["cargo install some-other-tool"], (
        "leading whitespace on the continuation line must be preserved"
    )
    assert source_build_violations(script), (
        "a whitespace-separated install on the next line must be reported"
    )


def test_an_approved_install_split_across_a_continuation_stays_exempt() -> None:
    """Splitting the reviewed install token across a continuation does not evade it."""
    split = APPROVED.replace("install", "ins\\\ntall", 1)
    assert not source_build_violations(split), (
        "the joined continuation is still the reviewed command"
    )


def test_an_approved_install_with_an_argument_continuation_stays_exempt() -> None:
    """A continuation between arguments still leaves the reviewed command exempt."""
    split = APPROVED.replace(" cargo-public-api", "\\\n    cargo-public-api", 1)
    assert executable_lines(split) == [split.replace("\\\n", "")], (
        "the shell splices the continuation between arguments"
    )
    assert not source_build_violations(split), (
        "the command joined across an argument continuation is still reviewed"
    )


def test_a_folded_run_scalar_is_detected() -> None:
    """A folded `run:` that YAML joins into one line is still a source build."""
    text = (
        "jobs:\n"
        "  build:\n"
        "    steps:\n"
        "      - run: >-\n"
        "          cargo\n"
        "          install some-other-tool --locked\n"
    )
    assert any(
        "cargo install some-other-tool" in v for v in source_build_violations(text)
    ), "a folded run scalar must be decoded before matching"


def test_inline_and_block_run_forms_are_both_classified() -> None:
    """An approved install passes and an unapproved one fails in either form."""
    inline_ok = f"jobs:\n  j:\n    steps:\n      - run: {APPROVED}\n"
    block_ok = "jobs:\n  j:\n    steps:\n      - run: |\n" + f"          {APPROVED}\n"
    inline_bad = "jobs:\n  j:\n    steps:\n      - run: cargo install other\n"
    block_bad = (
        "jobs:\n  j:\n    steps:\n      - run: |\n          cargo install other\n"
    )
    assert not source_build_violations(inline_ok), "inline approval must pass"
    assert not source_build_violations(block_ok), "block approval must pass"
    assert source_build_violations(inline_bad) == ["cargo install other"], (
        "inline unapproved install must fail"
    )
    assert source_build_violations(block_bad) == ["cargo install other"], (
        "block unapproved install must fail"
    )


def test_a_quoted_run_scalar_is_classified_by_its_value() -> None:
    """An approved install in a single-quoted `run:` scalar is not a violation."""
    text = f"jobs:\n  j:\n    steps:\n      - run: '{APPROVED}'\n"
    assert not source_build_violations(text), (
        "a quoted scalar must be compared by its value, not its wrapper"
    )
    rejected = "jobs:\n  j:\n    steps:\n      - run: 'cargo install some-other-tool'\n"
    assert source_build_violations(rejected) == ["cargo install some-other-tool"], (
        "an unapproved install in a quoted scalar must still be reported"
    )


def test_a_uses_only_workflow_is_not_scanned_as_a_bare_snippet() -> None:
    """A workflow with no run steps contributes no raw YAML to scan."""
    text = (
        "name: Audit cargo install policy\n"
        "on: push\n"
        "jobs:\n"
        "  audit:\n"
        "    runs-on: ubuntu-latest\n"
        "    steps:\n"
        "      - uses: actions/checkout@v4\n"
    )
    assert not source_build_violations(text), (
        "a uses-only workflow must not report its name as a source build"
    )


def test_a_run_level_version_override_unpins_the_approved_install() -> None:
    """Reassigning the public-API version in a run script is rejected."""
    scripts = (
        f"export CARGO_PUBLIC_API_VERSION=0.54.0\n{APPROVED}\n",
        f"CARGO_PUBLIC_API_VERSION=0.54.0 {APPROVED}",
    )
    for script in scripts:
        violations = source_build_violations(script)
        assert any(
            "CARGO_PUBLIC_API_VERSION=0.54.0" in violation for violation in violations
        ), f"a run-level version override must be reported: {script!r}"


def test_an_append_assignment_to_the_version_pin_is_rejected() -> None:
    """An append assignment after an unset still unpins the reviewed install."""
    script = (
        "unset CARGO_PUBLIC_API_VERSION\n"
        "CARGO_PUBLIC_API_VERSION+=0.54.0\n"
        f"{APPROVED}\n"
    )
    assert source_build_violations(script) == ["CARGO_PUBLIC_API_VERSION+=0.54.0"], (
        "an append assignment must be reported as a version override"
    )


def test_a_step_level_version_override_is_rejected() -> None:
    """A step-level `env` entry cannot shadow the reviewed job pin."""
    text = (
        "jobs:\n"
        "  lint:\n"
        "    env:\n"
        "      CARGO_PUBLIC_API_VERSION: '0.53.0'\n"
        "    steps:\n"
        "      - name: Install cargo-public-api\n"
        "        env:\n"
        "          CARGO_PUBLIC_API_VERSION: '0.54.0'\n"
        "        run: |\n"
        f"          {APPROVED}\n"
    )
    assert source_build_violations(text) == [
        "step env CARGO_PUBLIC_API_VERSION=0.54.0"
    ], "a step-level version override must be reported"


def test_a_job_level_version_pin_is_not_reported() -> None:
    """The reviewed job-level pin is not a step-level override."""
    text = (
        "jobs:\n"
        "  lint:\n"
        "    env:\n"
        "      CARGO_PUBLIC_API_VERSION: '0.53.0'\n"
        "    steps:\n"
        "      - name: Install cargo-public-api\n"
        "        run: |\n"
        f"          {APPROVED}\n"
    )
    assert not source_build_violations(text), "the job-level pin must remain accepted"


def test_the_exception_is_still_exercised() -> None:
    """An exception that no workflow uses must not linger."""
    workflow_directory = ROOT / ".github" / "workflows"
    lines = [
        line
        for name in workflow_names()
        for script in _run_scripts(
            (workflow_directory / name).read_text(encoding="utf-8")
        )
        for line in executable_lines(script)
    ]
    assert any(is_exception(line) for line in lines), (
        f"stale source-build exception: {APPROVED!r}"
    )


def _run_scripts(text: str) -> list[str]:
    """Return the decoded run scripts of a workflow text."""
    from source_build_support import decoded_run_values

    return decoded_run_values(text)
