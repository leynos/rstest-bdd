"""Unit tests for the gate's command construction and configuration parsing.

The process-level tests in ``test_check_public_api`` drive the whole gate; these
tests pin the argv the gate hands Cargo and the configuration validation,
which a subprocess test would only show indirectly.
"""

from pathlib import Path

import pytest
from public_api_commands import (
    ConfigurationError,
    GateConfiguration,
    PublicApiInvocation,
)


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


def test_invalid_version_is_rejected(tmp_path: Path) -> None:
    """A doubled-dot version is refused before Cargo sees it."""
    from public_api_commands import read_configuration

    config = tmp_path / "gate.toml"
    config.write_text(
        'package = "rstest-bdd"\npublished-version = "1.2..3"\n', encoding="utf-8"
    )
    with pytest.raises(ConfigurationError):
        read_configuration(config)


def test_valid_prerelease_version_is_accepted(tmp_path: Path) -> None:
    """A dotted pre-release and build metadata are accepted."""
    from public_api_commands import read_configuration

    config = tmp_path / "gate.toml"
    config.write_text(
        'package = "rstest-bdd"\npublished-version = "0.6.0-rc.1+build.5"\n',
        encoding="utf-8",
    )
    configuration = read_configuration(config)
    assert configuration.published_version == "0.6.0-rc.1+build.5", (
        "a valid pre-release version must be accepted"
    )
