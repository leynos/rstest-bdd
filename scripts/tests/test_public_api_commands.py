"""Unit tests for the gate's command construction and configuration parsing.

The process-level tests in ``test_check_public_api`` drive the whole gate; these
tests pin the argv the gate hands Cargo and the configuration validation,
which a subprocess test would only show indirectly.
"""

from pathlib import Path

import pytest
from public_api_cargo_stand_in import write_cargo_stand_in
from public_api_commands import PublicApiInvocation
from public_api_configuration import ConfigurationError, GateConfiguration


def _invocation(
    *,
    all_features: bool,
    features: tuple[str, ...],
) -> PublicApiInvocation:
    """Build an invocation over the given feature selection for argv checks."""
    return PublicApiInvocation(
        root=Path(),
        cargo="cargo",
        toolchain="nightly-test",
        configuration=GateConfiguration(
            package="rstest-bdd",
            published_version="0.6.0",
            all_features=all_features,
            features=features,
        ),
    )


def test_each_feature_is_a_separate_flag() -> None:
    """Two features become two `--features` flags, not one comma-joined value."""
    argv = _invocation(
        all_features=False, features=("testing", "test-support")
    ).base_argv()
    flags = [argv[index + 1] for index, arg in enumerate(argv) if arg == "--features"]
    assert flags == ["testing", "test-support"], (
        "each feature must reach Cargo as its own --features value"
    )


def test_no_features_emits_no_feature_flag() -> None:
    """An empty feature list adds no `--features` flag."""
    argv = _invocation(all_features=False, features=()).base_argv()
    assert "--features" not in argv, "no feature selection means no flag"


@pytest.mark.parametrize(
    "version",
    [
        "1.2..3",
        "00.6.0",
        "1.02.3",
        "0.6.0-01",
        "0.6.0-rc.01",
        "1\u0660.6.0",
        "0.6.0-1\u0660",
        "0.6.0-\u0661rc",
    ],
)
def test_invalid_version_is_rejected(tmp_path: Path, version: str) -> None:
    """Malformed or non-ASCII-digit SemVer is refused before Cargo sees it."""
    from public_api_configuration import read_configuration

    config = tmp_path / "gate.toml"
    config.write_text(
        f'package = "rstest-bdd"\npublished-version = "{version}"\n', encoding="utf-8"
    )
    with pytest.raises(ConfigurationError):
        read_configuration(config)


def test_nul_in_package_or_feature_is_rejected(tmp_path: Path) -> None:
    """A NUL byte is a configuration error, not a ValueError from Popen."""
    from public_api_configuration import read_configuration

    for body in (
        'package = "rstest-bdd\\u0000"\npublished-version = "0.6.0"\n',
        (
            'package = "rstest-bdd"\npublished-version = "0.6.0"\n'
            'features = ["a\\u0000b"]\n'
        ),
    ):
        config = tmp_path / "gate.toml"
        config.write_text(body, encoding="utf-8")
        with pytest.raises(ConfigurationError, match="NUL"):
            read_configuration(config)


def test_joined_feature_entries_are_rejected(tmp_path: Path) -> None:
    """One feature per entry: a joined comma or space is refused."""
    from public_api_configuration import read_configuration

    for entry in ('"diagnostics,test-support"', '"diagnostics test-support"'):
        config = tmp_path / "gate.toml"
        config.write_text(
            'package = "rstest-bdd"\npublished-version = "0.6.0"\n'
            f"features = [{entry}]\n",
            encoding="utf-8",
        )
        with pytest.raises(ConfigurationError, match="one feature"):
            read_configuration(config)


def test_published_diff_isolates_its_build_directory_by_selection(
    tmp_path: Path,
) -> None:
    """Different feature selections get different published build directories."""
    root = tmp_path / "repository"
    plain = PublicApiInvocation(
        root=root,
        cargo="cargo",
        toolchain="nightly-test",
        configuration=GateConfiguration(
            package="rstest-bdd", published_version="0.6.0"
        ),
    )
    selected = PublicApiInvocation(
        root=root,
        cargo="cargo",
        toolchain="nightly-test",
        configuration=GateConfiguration(
            package="rstest-bdd",
            published_version="0.6.0",
            all_features=False,
            features=("diagnostics",),
        ),
    )
    first = plain.diff_argv()
    second = selected.diff_argv()
    index = first.index("--target-dir")
    first_dir = Path(first[index + 1])
    assert first_dir != Path(second[second.index("--target-dir") + 1]), (
        "a different feature selection must not share a published build directory"
    )
    assert not first_dir.is_relative_to(root), (
        "the published build root must stay outside the workspace"
    )
    assert first.index("--target-dir") < first.index("diff"), (
        "the target directory is a global option of the tool"
    )


def test_valid_prerelease_version_is_accepted(tmp_path: Path) -> None:
    """A dotted pre-release and build metadata are accepted."""
    from public_api_configuration import read_configuration

    config = tmp_path / "gate.toml"
    config.write_text(
        'package = "rstest-bdd"\npublished-version = "0.6.0-rc.1+build.5"\n',
        encoding="utf-8",
    )
    configuration = read_configuration(config)
    assert configuration.published_version == "0.6.0-rc.1+build.5", (
        "a valid pre-release version must be accepted"
    )


def test_no_default_features_emits_its_flag() -> None:
    """`no_default_features` adds `--no-default-features`."""
    invocation = PublicApiInvocation(
        root=Path(),
        cargo="cargo",
        toolchain="nightly-test",
        configuration=GateConfiguration(
            package="rstest-bdd",
            published_version="0.6.0",
            all_features=False,
            no_default_features=True,
        ),
    )
    assert "--no-default-features" in invocation.base_argv(), (
        "the no-default-features selection must reach Cargo"
    )


def test_all_features_emits_its_flag() -> None:
    """`all_features` adds `--all-features`."""
    invocation = _invocation(all_features=True, features=())
    assert "--all-features" in invocation.base_argv(), (
        "the all-features selection must reach Cargo"
    )


def test_version_and_diff_argv_name_the_operations() -> None:
    """The version and diff argv select the right subcommands."""
    invocation = _invocation(all_features=True, features=())
    assert invocation.version_argv()[-1] == "--version", (
        "the version query must end with --version"
    )
    assert invocation.diff_argv()[-2:] == ("diff", "0.6.0"), (
        "the diff must name the published version"
    )


@pytest.mark.parametrize(
    ("body", "needle"),
    [
        ('published-version = "0.6.0"\n', "package must be a non-empty string"),
        ('package = ""\npublished-version = "0.6.0"\n', "package must be"),
        ('package = "p"\n', "published-version must be"),
        (
            'package = "p"\npublished-version = "0.6.0"\nall-features = "x"\n',
            "all-features must be true or false",
        ),
        (
            'package = "p"\npublished-version = "0.6.0"\nfeatures = "x"\n',
            "features must be a list",
        ),
        (
            'package = "p"\npublished-version = "0.6.0"\nfeatures = ["a", ""]\n',
            "features must be a list",
        ),
        (
            'package = "p"\npublished-version = "0.6.0"\nunknown = 1\n',
            "unknown configuration keys: unknown",
        ),
    ],
)
def test_configuration_validation_errors(
    tmp_path: Path, body: str, needle: str
) -> None:
    """Every invalid configuration shape raises with a naming message."""
    from public_api_configuration import read_configuration

    config = tmp_path / "gate.toml"
    config.write_text(body, encoding="utf-8")
    with pytest.raises(ConfigurationError, match=needle):
        read_configuration(config)


def test_missing_configuration_reports_the_path(tmp_path: Path) -> None:
    """A missing file names the path and the remedy."""
    from public_api_configuration import read_configuration

    config = tmp_path / "absent.toml"
    with pytest.raises(ConfigurationError, match="gate configuration is missing"):
        read_configuration(config)


def test_invalid_toml_reports_a_parse_error(tmp_path: Path) -> None:
    """Malformed TOML reports a parse error, not a crash."""
    from public_api_configuration import read_configuration

    config = tmp_path / "gate.toml"
    config.write_text("not = [valid\n", encoding="utf-8")
    with pytest.raises(ConfigurationError, match="invalid TOML"):
        read_configuration(config)


def _invocation_for(cargo: Path, tmp_path: Path) -> PublicApiInvocation:
    """Build an invocation that runs *cargo* in *tmp_path*."""
    return PublicApiInvocation(
        root=tmp_path,
        cargo=str(cargo),
        toolchain="nightly-test",
        configuration=GateConfiguration(
            package="rstest-bdd", published_version="0.6.0"
        ),
    )


def test_check_tool_version_accepts_the_pinned_version(tmp_path: Path) -> None:
    """A matching version passes; a different one raises ToolVersionError."""
    from public_api_commands import ToolVersionError, check_tool_version

    cargo = write_cargo_stand_in(tmp_path, 'print("cargo-public-api 0.53.0")\n')
    invocation = _invocation_for(cargo, tmp_path)
    check_tool_version(invocation, "0.53.0")
    with pytest.raises(ToolVersionError, match=r"0\.52\.0 is required, found 0\.53\.0"):
        check_tool_version(invocation, "0.52.0")


def test_current_listing_and_published_diff_return_stdout(tmp_path: Path) -> None:
    """The listing and diff wrappers return the tool's standard output."""
    from public_api_commands import current_listing, published_diff

    cargo = write_cargo_stand_in(
        tmp_path, "import sys\nprint(' '.join(sys.argv[1:]))\n"
    )
    invocation = _invocation_for(cargo, tmp_path)
    assert "public-api" in current_listing(invocation), "listing runs public-api"
    assert "diff 0.6.0" in published_diff(invocation), "diff names the version"


def test_a_failed_command_raises_command_error_with_exit(tmp_path: Path) -> None:
    """A non-zero exit raises CommandError carrying the status and stderr."""
    from public_api_commands import CommandError, current_listing

    cargo = write_cargo_stand_in(
        tmp_path,
        "import sys\nprint('boom', file=sys.stderr)\nsys.exit(3)\n",
    )
    invocation = _invocation_for(cargo, tmp_path)
    with pytest.raises(CommandError) as raised:
        current_listing(invocation)
    assert raised.value.returncode == 3, "the exit status must be preserved"
    assert "boom" in raised.value.stderr, "the tool's stderr must be preserved"
    assert "failed with exit 3" in str(raised.value), "the message names the exit"


def test_an_unstartable_command_raises_command_error_without_status(
    tmp_path: Path,
) -> None:
    """A missing executable raises CommandError with no status."""
    from public_api_commands import CommandError, current_listing

    invocation = _invocation_for(tmp_path / "no-such-cargo", tmp_path)
    with pytest.raises(CommandError) as raised:
        current_listing(invocation)
    assert raised.value.returncode is None, "a start failure has no exit status"
    assert "could not be started" in str(raised.value), (
        "the message must state the command could not start"
    )


def test_non_utf8_configuration_is_rejected(tmp_path: Path) -> None:
    """A configuration file that is not UTF-8 is a named configuration error."""
    from public_api_configuration import read_configuration

    config = tmp_path / "gate.toml"
    config.write_bytes(b'package = "p"\npublished-version = "\xff\xfe"\n')
    with pytest.raises(ConfigurationError, match="not UTF-8"):
        read_configuration(config)


def test_a_directory_as_configuration_is_rejected(tmp_path: Path) -> None:
    """A path that is a directory, not a file, is a named configuration error."""
    from public_api_configuration import read_configuration

    directory = tmp_path / "gate.toml"
    directory.mkdir()
    with pytest.raises(ConfigurationError, match="could not be read"):
        read_configuration(directory)
