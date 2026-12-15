"""Contract tests for the workflow source-build exception list."""

from source_build_support import (
    SOURCE_BUILD_EXCEPTIONS,
    executable_commands,
    joined_commands,
    source_build_violations,
)
from workflow_queries import workflow_names
from workflow_support import ROOT


def test_joined_commands_joins_a_backslash_continuation() -> None:
    """A continued install becomes one command for the exception match."""
    text = "cargo install cargo-public-api \\\n  --version 1.2.3 --locked\n"
    assert joined_commands(text) == [
        "cargo install cargo-public-api --version 1.2.3 --locked"
    ], "the continuation must join into one command"


def test_the_reviewed_exception_is_not_a_violation() -> None:
    """The exact pinned install the gate uses is permitted."""
    command = SOURCE_BUILD_EXCEPTIONS[0][0]
    assert not source_build_violations(command), (
        "the reviewed cargo-public-api install must pass"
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
    text = (
        "cargo  install some-other-tool\n"
        "cargo +nightly install some-other-tool\n"
        "cargo\tinstall some-other-tool\n"
    )
    violations = source_build_violations(text)
    assert violations == [
        "cargo  install some-other-tool",
        "cargo +nightly install some-other-tool",
        "cargo\tinstall some-other-tool",
    ], "variable spacing and toolchain selectors must still be detected"


def test_global_options_and_binstall_are_handled() -> None:
    """Global options are still source builds; `cargo binstall` is not."""
    text = (
        "cargo --locked install some-other-tool\n"
        "cargo -q install some-other-tool\n"
        "cargo --color never install some-other-tool\n"
        "cargo --config cfg.toml install some-other-tool\n"
        "cargo --config 'a = 1' install some-other-tool\n"
        "cargo --config='a = 1' install some-other-tool\n"
        "cargo binstall some-tool\n"
    )
    violations = source_build_violations(text)
    assert violations == [
        "cargo --locked install some-other-tool",
        "cargo -q install some-other-tool",
        "cargo --color never install some-other-tool",
        "cargo --config cfg.toml install some-other-tool",
        "cargo --config 'a = 1' install some-other-tool",
        "cargo --config='a = 1' install some-other-tool",
    ], "every global-option form, quoted included, must be caught"


def test_the_exception_is_still_exercised() -> None:
    """An exception that no workflow uses must not linger."""
    workflow_directory = ROOT / ".github" / "workflows"
    commands = {
        command
        for name in workflow_names()
        for command in executable_commands(
            (workflow_directory / name).read_text(encoding="utf-8")
        )
    }
    for command, reason in SOURCE_BUILD_EXCEPTIONS:
        assert command in commands, (
            f"stale source-build exception: {command!r} ({reason})"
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
    assert source_build_violations(text) == [
        "cargo install some-other-tool --locked"
    ], "a folded run scalar must be decoded before matching"


def test_version_pin_and_locked_are_each_required() -> None:
    """Changing only the version, or only dropping `--locked`, is a violation."""
    reviewed = SOURCE_BUILD_EXCEPTIONS[0][0]
    wrong_version = reviewed.replace("${CARGO_PUBLIC_API_VERSION}", "0.1.0")
    no_locked = reviewed.replace(" --locked", "")
    violations = source_build_violations(f"{wrong_version}\n{no_locked}\n")
    assert violations == [wrong_version, no_locked], (
        "the exception must require both the pinned version and --locked"
    )


def test_inline_and_block_run_forms_are_both_classified() -> None:
    """An approved install passes and an unapproved one fails in either form."""
    approved = SOURCE_BUILD_EXCEPTIONS[0][0]
    inline_ok = f"jobs:\n  j:\n    steps:\n      - run: {approved}\n"
    block_ok = "jobs:\n  j:\n    steps:\n      - run: |\n" + f"          {approved}\n"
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


def test_a_shell_comment_is_not_a_source_build() -> None:
    """A comment mentioning `cargo install` beside `cargo binstall` is ignored."""
    text = (
        "jobs:\n  j:\n    steps:\n      - run: |\n"
        "          # Replace cargo install with a verified binary\n"
        "          cargo binstall some-tool\n"
    )
    assert not source_build_violations(text), (
        "a comment mentioning cargo install must not count as a source build"
    )


def test_a_real_install_beside_a_comment_is_still_rejected() -> None:
    """A comment does not mask a real install on the same script."""
    text = (
        "jobs:\n  j:\n    steps:\n      - run: |\n"
        "          # a note\n"
        "          cargo install some-other-tool\n"
    )
    assert source_build_violations(text) == ["cargo install some-other-tool"], (
        "a real install must still be reported"
    )


def test_a_comment_continuation_does_not_absorb_the_next_command() -> None:
    """A comment ending in backslash must not swallow the following install."""
    text = (
        "jobs:\n  j:\n    steps:\n      - run: |\n"
        "          # installation note \\\n"
        "          cargo install some-other-tool\n"
    )
    assert source_build_violations(text) == ["cargo install some-other-tool"], (
        "a comment continuation must not hide the next command"
    )


def test_a_quoted_run_scalar_is_classified_by_its_value() -> None:
    """An approved install in a single-quoted `run:` scalar is not a violation."""
    approved = SOURCE_BUILD_EXCEPTIONS[0][0]
    text = f"jobs:\n  j:\n    steps:\n      - run: '{approved}'\n"
    assert not source_build_violations(text), (
        "a quoted scalar must be compared by its value, not its wrapper"
    )
    rejected = "jobs:\n  j:\n    steps:\n      - run: 'cargo install some-other-tool'\n"
    assert source_build_violations(rejected) == ["cargo install some-other-tool"], (
        "an unapproved install in a quoted scalar must still be reported"
    )
