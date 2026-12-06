"""Tests for the generated package manifest release-contract gate."""

import re
import typing as typ
from pathlib import Path

import pytest
from check_published_workspace_dependencies import (
    ReleaseContractError,
    VersionKey,
    _main,
    parse_version,
    validate_staged_package_manifests,
)
from hypothesis import given
from hypothesis import strategies as st

if typ.TYPE_CHECKING:
    import collections.abc as cabc

WORKSPACE_VERSION = "0.6.1"


def write_manifest(path: Path, text: str) -> None:
    """Create *path* and write its UTF-8 TOML *text*."""
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


@pytest.fixture
def release_fixture(
    tmp_path: Path,
) -> cabc.Callable[[str], tuple[Path, Path]]:
    """Return a builder for two-crate staged release fixtures."""

    def build(patterns_requirement: str) -> tuple[Path, Path]:
        """Create one staged release fixture with a patterns requirement."""
        repository = Path(tmp_path) / "repository"
        staged_dir = repository / "target" / "published-gpui-e2e"
        write_manifest(
            repository / "Cargo.toml",
            f'[workspace.package]\nversion = "{WORKSPACE_VERSION}"\n',
        )
        write_manifest(
            repository / "lading.toml",
            '[publish]\norder = ["rstest-bdd-patterns", "rstest-bdd-macros"]\n',
        )
        write_manifest(
            staged_dir / f"rstest-bdd-patterns-{WORKSPACE_VERSION}" / "Cargo.toml",
            '[package]\nname = "rstest-bdd-patterns"\nversion = "0.6.1"\n',
        )
        write_manifest(
            staged_dir / f"rstest-bdd-macros-{WORKSPACE_VERSION}" / "Cargo.toml",
            '[package]\nname = "rstest-bdd-macros"\nversion = "0.6.1"\n'
            f'\n[dependencies]\nrstest-bdd-patterns = "{patterns_requirement}"\n',
        )
        return repository, staged_dir

    return build


def test_accepts_current_internal_dependency_lower_bound(
    release_fixture: cabc.Callable[[str], tuple[Path, Path]],
) -> None:
    """A generated manifest may depend on the current workspace release."""
    repository, staged_dir = release_fixture(WORKSPACE_VERSION)

    validate_staged_package_manifests(repository, staged_dir)


@pytest.mark.parametrize(
    "requirement",
    ["0.6.0", f"{WORKSPACE_VERSION}-rc.1"],
    ids=("older-release", "prerelease-of-current"),
)
def test_rejects_stale_internal_dependency_lower_bound(
    release_fixture: cabc.Callable[[str], tuple[Path, Path]],
    requirement: str,
) -> None:
    """A generated manifest cannot resolve an older or prerelease API."""
    repository, staged_dir = release_fixture(requirement)

    with pytest.raises(
        ReleaseContractError,
        match=rf"rstest-bdd-patterns lower bound {re.escape(requirement)}",
    ):
        validate_staged_package_manifests(repository, staged_dir)


@pytest.mark.parametrize(
    ("requirement", "is_stale"),
    [(WORKSPACE_VERSION, False), ("0.6.0", True)],
    ids=("current-release", "stale-release"),
)
def test_checks_target_qualified_dependency_lower_bound(
    release_fixture: cabc.Callable[[str], tuple[Path, Path]],
    requirement: str,
    *,
    is_stale: bool,
) -> None:
    """Target-qualified dependencies must require the current release API."""
    repository, staged_dir = release_fixture(WORKSPACE_VERSION)
    write_manifest(
        staged_dir / f"rstest-bdd-macros-{WORKSPACE_VERSION}" / "Cargo.toml",
        '[package]\nname = "rstest-bdd-macros"\nversion = "0.6.1"\n'
        "\n[target.'cfg(unix)'.dependencies]\n"
        f'rstest-bdd-patterns = "{requirement}"\n',
    )

    if is_stale:
        with pytest.raises(
            ReleaseContractError,
            match=r"rstest-bdd-patterns lower bound 0\.6\.0",
        ):
            validate_staged_package_manifests(repository, staged_dir)
    else:
        validate_staged_package_manifests(repository, staged_dir)


@pytest.mark.parametrize(
    ("requirement", "expected"),
    [
        ("0.6", (0, 6, 0, 1, ())),
        ("^0", (0, 0, 0, 1, ())),
        (">=0.6.1, <0.7", (0, 6, 1, 1, ())),
        ("0.7.0+build.5", (0, 7, 0, 1, ())),
        ("0.7.0-rc.1", (0, 7, 0, 0, ((1, 0, "rc"), (0, 1, "")))),
    ],
)
def test_parses_cargo_version_lower_bounds(
    requirement: str, expected: VersionKey
) -> None:
    """Cargo requirements retain explicit lower bounds with omitted components."""
    assert parse_version(requirement, "dependency") == expected, (
        "the release contract must retain the requirement's lower bound"
    )


def test_prerelease_bound_sorts_below_its_release() -> None:
    """A prerelease bound is older than the release with the same core."""
    assert parse_version("0.7.0-rc.1", "dependency") < parse_version(
        "0.7.0", "dependency"
    ), "a prerelease must not satisfy a stable workspace release"

    assert parse_version("0.7.0-rc.2", "dependency") < parse_version(
        "0.7.0-rc.10", "dependency"
    ), "numeric prerelease identifiers must compare numerically"


@pytest.mark.parametrize("requirement", ["<0.6.1", "<=0.6.1", ">0.6.1"])
def test_rejects_requirements_without_a_lower_bound(requirement: str) -> None:
    """Upper-only requirements cannot guarantee the current release API."""
    with pytest.raises(ReleaseContractError, match="cannot determine"):
        parse_version(requirement, "dependency")


NUMERIC_BOUND = st.tuples(
    st.integers(min_value=0, max_value=9),
    st.integers(min_value=0, max_value=20),
    st.integers(min_value=0, max_value=50),
)


@given(bounds=st.lists(NUMERIC_BOUND, min_size=1, max_size=4))
def test_property_lower_bound_is_the_highest_clause(
    bounds: list[tuple[int, int, int]],
) -> None:
    """A multi-clause requirement's bound is its highest explicit lower bound."""
    requirement = ", ".join(".".join(map(str, bound)) for bound in bounds)
    expected = max((*bound, 1, ()) for bound in bounds)

    assert parse_version(requirement, "dependency") == expected, (
        "the lower bound must be the maximum of the requirement's clauses"
    )


@given(operator=st.sampled_from(["<", "<=", ">"]), bound=NUMERIC_BOUND)
def test_property_rejects_upper_only_requirements(
    operator: str, bound: tuple[int, int, int]
) -> None:
    """A requirement with only upper bounds has no lower bound to check."""
    requirement = operator + ".".join(map(str, bound))

    with pytest.raises(ReleaseContractError, match="cannot determine"):
        parse_version(requirement, "dependency")


@pytest.mark.parametrize("requirement", [WORKSPACE_VERSION, "0.6.0"])
def test_checks_a_renamed_internal_dependency(
    release_fixture: cabc.Callable[[str], tuple[Path, Path]],
    requirement: str,
) -> None:
    """A `package` rename still matches the dependency to the release train."""
    repository, staged_dir = release_fixture(WORKSPACE_VERSION)
    write_manifest(
        staged_dir / f"rstest-bdd-macros-{WORKSPACE_VERSION}" / "Cargo.toml",
        '[package]\nname = "rstest-bdd-macros"\nversion = "0.6.1"\n'
        "\n[dependencies]\n"
        f'patterns = {{ package = "rstest-bdd-patterns", '
        f'version = "{requirement}" }}\n',
    )

    if requirement == WORKSPACE_VERSION:
        validate_staged_package_manifests(repository, staged_dir)
        return

    with pytest.raises(
        ReleaseContractError, match=r"rstest-bdd-patterns lower bound 0\.6\.0"
    ):
        validate_staged_package_manifests(repository, staged_dir)


STAGED_MACROS_MANIFEST = (
    '[package]\nname = "rstest-bdd-macros"\nversion = "0.6.1"\n'
    "\n[dependencies]\nrstest-bdd-patterns = {version}\n"
)


@pytest.mark.parametrize(
    ("corruption", "message"),
    [
        ("remove-manifest", "cannot read"),
        ("invalid-toml", "cannot read"),
        ("non-string-version", "must be a string version requirement"),
        ("invalid-order", "must be a list of package names"),
    ],
)
def test_rejects_malformed_staged_releases(
    release_fixture: cabc.Callable[[str], tuple[Path, Path]],
    corruption: str,
    message: str,
) -> None:
    """A malformed staged manifest or release train fails closed."""
    repository, staged_dir = release_fixture(WORKSPACE_VERSION)
    macros = staged_dir / f"rstest-bdd-macros-{WORKSPACE_VERSION}" / "Cargo.toml"

    match corruption:
        case "remove-manifest":
            macros.unlink()
        case "invalid-toml":
            macros.write_text("this is not toml [", encoding="utf-8")
        case "non-string-version":
            macros.write_text(
                STAGED_MACROS_MANIFEST.format(version="{ version = 1 }"),
                encoding="utf-8",
            )
        case "invalid-order":
            write_manifest(repository / "lading.toml", "[publish]\norder = 3\n")

    with pytest.raises(ReleaseContractError, match=message):
        validate_staged_package_manifests(repository, staged_dir)


def test_cli_reports_a_satisfied_release(
    release_fixture: cabc.Callable[[str], tuple[Path, Path]],
    capsys: pytest.CaptureFixture[str],
) -> None:
    """The CLI exits zero and states the contract holds for a valid release."""
    repository, staged_dir = release_fixture(WORKSPACE_VERSION)

    status = _main(["--repository", str(repository), "--staged-dir", str(staged_dir)])

    assert status == 0, "a satisfied release contract must exit successfully"
    assert "require the current workspace release version" in capsys.readouterr().out, (
        "a satisfied release must report the contract holds"
    )


def test_cli_reports_a_stale_bound(
    release_fixture: cabc.Callable[[str], tuple[Path, Path]],
    capsys: pytest.CaptureFixture[str],
) -> None:
    """The CLI exits one and reports the stale bound on standard error."""
    repository, staged_dir = release_fixture("0.6.0")

    status = _main(["--repository", str(repository), "--staged-dir", str(staged_dir)])

    assert status == 1, "a violated release contract must exit with status one"
    assert "is older than workspace release" in capsys.readouterr().err, (
        "a stale bound must be reported on standard error"
    )
