"""The v0.7.0 qualification matrix of fresh downstream consumers.

Each case is a standalone Cargo workspace depending on the candidate crates at
their exact versions. Library and adapter cases compile and run at the 1.88
floor; the CLI case builds the packaged `cargo-bdd` binary at its own 1.89
floor. The canary sources reuse the repository's public scenario patterns —
the prelude fixture, the Tokio reminders example, and the GPUI harness
attributes — so a consumer exercises the same public surface users do.

Test-only features (`rstest-bdd-harness`'s `testing`,
`nested-cargo-process-tree`, `localization`, `test-support`) are described here
rather than compiled as consumer features: the consumer-facing surface of the
harness is the `test-support` selection, which is its own case so the optional
`cargo_metadata` graph becomes visible.
"""

import typing as typ

from release_canaries import (
    CLI_CANARY,
    DIAGNOSTICS_CANARY,
    GPUI_CANARY,
    GPUI_FEATURE,
    HARNESS_TEST_SUPPORT_CANARY,
    MACROS_CTV_CANARY,
    MACROS_FEATURE,
    NODEFAULT_CANARY,
    PATTERNS_POLICY_CANARY,
    PRELUDE_FEATURE,
    PRELUDE_SCENARIO,
    TOKIO_FEATURE,
    TOKIO_SCENARIO,
)
from release_consumer import Case

if typ.TYPE_CHECKING:
    import collections.abc as cabc

LIBRARY_FLOOR = "1.88"
CLI_FLOOR = "1.89"

#: Manifest requirements for non-first-party roots, matching the workspace
#: declarations these canaries imitate.
EXTERNAL_REQUIREMENTS = {
    "rstest": "0.26.1",
    "tokio": "1",
    "gpui": "0.2.2",
}


def _roots(
    *spec: tuple[str, tuple[str, ...], bool],
) -> tuple[tuple[str, str, tuple[str, ...], bool], ...]:
    """Return ``(name, requirement, features, default)`` consumer roots.

    First-party crates are pinned to the exact release under test; external
    crates use the workspace's declared requirement so the case selects the
    same third-party surface users select.

    Returns
    -------
    tuple[tuple[str, str, tuple[str, ...], bool], ...]
        Root tuples of (name, requirement, features, default_features).
    """
    return tuple(
        (
            name,
            EXTERNAL_REQUIREMENTS.get(name, "=0.7.0"),
            features,
            default,
        )
        for name, features, default in spec
    )


def library_cases() -> tuple[Case, ...]:
    """Return the nine library and adapter cases at the 1.88 floor.

    Returns
    -------
    tuple[Case, ...]
        The library-scenario, nodefault, diagnostics, macros, Tokio, harness,
        patterns/policy and GPUI adapter cases.
    """
    return (
        Case(
            name="library-scenario",
            floor=LIBRARY_FLOOR,
            roots=_roots(
                ("rstest-bdd", (), True),
                ("rstest", (), True),
            ),
            source="candidate",
            canary=PRELUDE_SCENARIO,
            fixtures=(("features/counter.feature", PRELUDE_FEATURE),),
        ),
        Case(
            name="library-scenario-nodefault",
            floor=LIBRARY_FLOOR,
            roots=_roots(
                ("rstest-bdd", (), False),
                ("rstest", (), True),
            ),
            source="candidate",
            canary=NODEFAULT_CANARY,
            fixtures=(("features/counter.feature", PRELUDE_FEATURE),),
        ),
        Case(
            name="library-diagnostics",
            floor=LIBRARY_FLOOR,
            roots=_roots(("rstest-bdd", ("diagnostics",), True)),
            source="candidate",
            canary=DIAGNOSTICS_CANARY,
        ),
        Case(
            name="macros-ctv",
            floor=LIBRARY_FLOOR,
            roots=_roots(
                ("rstest-bdd-macros", ("compile-time-validation",), True),
                ("rstest-bdd", (), True),
                ("rstest", (), True),
            ),
            source="candidate",
            canary=MACROS_CTV_CANARY,
            fixtures=(("features/macros.feature", MACROS_FEATURE),),
        ),
        Case(
            name="macros-strict",
            floor=LIBRARY_FLOOR,
            roots=_roots(
                ("rstest-bdd-macros", ("strict-compile-time-validation",), True),
                ("rstest-bdd", (), True),
                ("rstest", (), True),
            ),
            source="candidate",
            canary=MACROS_CTV_CANARY,
            fixtures=(("features/macros.feature", MACROS_FEATURE),),
        ),
        Case(
            name="tokio-scenario",
            floor=LIBRARY_FLOOR,
            roots=_roots(
                ("rstest-bdd", (), True),
                ("rstest-bdd-harness-tokio", (), True),
                ("rstest", (), True),
                ("tokio", ("rt", "macros"), True),
            ),
            source="candidate",
            canary=TOKIO_SCENARIO,
            fixtures=(("features/tokio.feature", TOKIO_FEATURE),),
        ),
        Case(
            name="harness-test-support",
            floor=LIBRARY_FLOOR,
            roots=_roots(("rstest-bdd-harness", ("test-support",), True)),
            source="candidate",
            canary=HARNESS_TEST_SUPPORT_CANARY,
        ),
        Case(
            name="patterns-policy-macros",
            floor=LIBRARY_FLOOR,
            roots=_roots(
                ("rstest-bdd-patterns", (), True),
                ("rstest-bdd-policy", (), True),
            ),
            source="candidate",
            canary=PATTERNS_POLICY_CANARY,
        ),
        Case(
            name="gpui-adapter",
            floor=LIBRARY_FLOOR,
            roots=_roots(
                ("rstest-bdd-harness-gpui", (), True),
                ("rstest-bdd-macros", (), True),
                ("gpui", ("test-support",), False),
            ),
            source="candidate",
            canary=GPUI_CANARY,
            fixtures=(("features/gpui.feature", GPUI_FEATURE),),
        ),
    )


def case_features(case: Case) -> list[str]:
    """Return the enabled feature sets recorded for *case*.

    Parameters
    ----------
    case:
        The matrix case.

    Returns
    -------
    list[str]
        One ``name:features`` (or ``name:*``) string per root, with a
        ``(default-features = false)`` suffix when default features are off.
    """
    return [
        f"{name}:{'+'.join(features) if features else '*'}"
        + ("" if default else " (default-features = false)")
        for name, _, features, default in case.roots
    ]


def case_test_features(case: Case) -> list[str]:
    """Return Cargo feature arguments enabling ``case_fixtures``.

    ``#[scenario]`` tests are only generated under the library's test
    features, so a case with a Gherkin fixture enables the scenario and
    diagnostics features of its own roots; enabling them does not pull the
    CLI or ``ortho_config`` into the graph.

    Parameters
    ----------
    case:
        The matrix case.

    Returns
    -------
    list[str]
        ``--features`` arguments for the consumer's own package.
    """
    if not case.fixtures:
        return []
    features: list[str] = []
    for name, _, explicit, _ in case.roots:
        if name == "rstest-bdd":
            features.extend(["scenario", "diagnostics"])
            features.extend(explicit)
    if not features:
        return []
    unique = list(dict.fromkeys(features))
    return ["--features", ",".join(unique)]


def case_fixture_files(case: Case) -> dict[str, str]:
    """Return the feature files each canary reads, keyed by path.

    Parameters
    ----------
    case:
        The matrix case.

    Returns
    -------
    dict[str, str]
        Path to content for each fixture written beside the canary.
    """
    return dict(case.fixtures)


def cli_case() -> Case:
    """Return the CLI case at the 1.89 floor.

    Returns
    -------
    Case
        The ``cli-binary`` case.
    """
    return Case(
        name="cli-binary",
        floor=CLI_FLOOR,
        roots=_roots(("cargo-bdd", (), True)),
        source="candidate",
        canary=CLI_CANARY,
    )


def required_cases() -> tuple[Case, ...]:
    """Return the complete required case matrix.

    Returns
    -------
    tuple[Case, ...]
        The nine library/adapter cases followed by the CLI case.
    """
    return (*library_cases(), cli_case())


def case_by_name(name: str) -> Case:
    """Return the required case named *name*.

    Parameters
    ----------
    name:
        Case identifier.

    Returns
    -------
    Case
        The matching case.

    Raises
    ------
    KeyError
        If *name* is not a required case.
    """
    for case in required_cases():
        if case.name == name:
            return case
    message = f"unknown case {name!r}"
    raise KeyError(message)


def select_cases(names: cabc.Sequence[str]) -> tuple[Case, ...]:
    """Return the cases named in *names*, or every required case.

    Parameters
    ----------
    names:
        Case identifiers to select; empty selects the whole matrix.

    Returns
    -------
    tuple[Case, ...]
        The selected cases in the requested order.
    """
    if not names:
        return required_cases()
    return tuple(case_by_name(name) for name in names)
