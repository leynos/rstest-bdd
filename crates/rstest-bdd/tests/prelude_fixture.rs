//! Builds and runs the standalone consumer fixtures under `tests/fixtures/`.
//!
//! `prelude_only` is the load-bearing claim of roadmap 11.2.2: a real crate
//! whose manifest names only `rstest-bdd` and `rstest` writes complete
//! scenarios through `rstest_bdd::prelude`, including a typed data table, and
//! runs them. Only a separate manifest exercises that, because the derive
//! resolves the runtime path from the *consuming* manifest through
//! `proc_macro_crate`; an in-crate test hits `FoundCrate::Itself` and proves
//! nothing about the case users are in.
//!
//! `macros_direct` is the negative control and R-10's coverage. It names
//! `rstest-bdd-macros` and imports the attributes from there, so the manifest
//! assertion below runs against a case where the crate is genuinely declared.
//! Without it, a reading that silently found nothing would report the prelude
//! fixture as clean for the wrong reason. It also keeps a compiled consumer of
//! the direct import path once no example names that crate any more.
//!
//! `renamed_rstest` proves both macro entry points address the name the
//! consuming manifest gave the dependency. `missing_rstest` is its compile-fail
//! counterpart: the test must fail with the actionable `rstest-bdd[E003]`
//! diagnostic, and the bare `unresolved import rstest` must be absent. Its
//! `callable` target is the compile-pass counterpart in the same manifest: a
//! callable `#[scenario(..., attributes = [])]` must build and run without
//! `rstest` because callable emission generates no test attribute.
//!
//! Every fixture is driven with the shared nested-Cargo helpers. The runnable
//! fixtures' cold dependency graph is compiled by the `nested_fixture_preparation`
//! test that `.config/nextest.toml` schedules first, so the timed assertions
//! reuse a stamped tree or fail fast naming `make prepare-nested-fixtures`. The
//! compile-fail fixture reuses the renamed fixture's graph and compiles only its
//! own test crate in the timed assertion.

use std::io;

use rstest_bdd_harness::nested_cargo;

#[path = "prelude_fixture/preparation.rs"]
mod preparation;

#[path = "prelude_fixture/support.rs"]
mod support;

use support::{Fixture, MACROS_CRATE, MACROS_DIRECT, MISSING_RSTEST, PRELUDE_ONLY, RENAMED_RSTEST};

/// The family claims its own units and no sibling family's.
///
/// Both fixtures build into the workspace profile that the rebuild experiment
/// also stamps and evicts by design. An empty declaration would claim the
/// whole profile, so this pins the two halves that keep the claim honest: the
/// fixture and path packages are owned unconditionally, and the lockfile's
/// registry packages are owned only when the build produced them.
#[test]
fn prelude_family_declares_its_owned_packages() -> io::Result<()> {
    use std::collections::BTreeSet;

    let preparation = preparation::describe()?;
    let owned: BTreeSet<&str> = preparation
        .owned_packages
        .iter()
        .map(String::as_str)
        .collect();
    let owned_if_built: BTreeSet<&str> = preparation
        .owned_if_built
        .iter()
        .map(String::as_str)
        .collect();

    for package in [
        "rstest-bdd-prelude-only-fixture",
        "rstest-bdd-macros-direct-fixture",
        "rstest-bdd-renamed-rstest-fixture",
        "rstest-bdd",
        "rstest-bdd-harness",
        "rstest-bdd-macros",
        "rstest-bdd-patterns",
        "rstest-bdd-policy",
    ] {
        assert!(
            owned.contains(package),
            "the prelude family must own `{package}` unconditionally; owned: {owned:?}"
        );
    }
    assert!(
        owned_if_built.contains("inventory"),
        "the prelude family must claim its registry dependency `inventory` if built"
    );
    for package in [
        "rstest-bdd-prelude-only-fixture",
        "rstest-bdd-macros-direct-fixture",
        "rstest-bdd-renamed-rstest-fixture",
        "rstest-bdd",
        "rstest-bdd-harness",
        "rstest-bdd-macros",
        "rstest-bdd-patterns",
        "rstest-bdd-policy",
    ] {
        assert!(
            !owned_if_built.contains(package),
            "`{package}` is claimed unconditionally and must not repeat in owned_if_built"
        );
    }

    Ok(())
}

/// Compile the runnable fixtures' graphs before the timed assertions run.
///
/// The name is the one `.config/nextest.toml` schedules with a preparation
/// budget, and the same one `make prepare-nested-fixtures` selects.
#[test]
fn nested_fixture_preparation() -> io::Result<()> {
    nested_cargo::prepare_now(&preparation::describe()?, preparation::prepare)
}

/// A consumer that names only the facade can write and run a scenario.
#[test]
fn prelude_only_fixture_runs_its_scenario() -> io::Result<()> { run_fixture(PRELUDE_ONLY) }

/// The macro crate's own entry point still works for a consumer that names it.
#[test]
fn macros_direct_fixture_runs_its_scenario() -> io::Result<()> { run_fixture(MACROS_DIRECT) }

/// A consumer that renames `rstest` can still write and run scenarios.
#[test]
fn renamed_rstest_fixture_runs_its_scenarios() -> io::Result<()> { run_fixture(RENAMED_RSTEST) }

/// Combined stdout and stderr, with completeness labels for diagnostics.
fn child_output(capture: &nested_cargo::ProcessCapture) -> String {
    format!(
        "stdout ({}):\n{}\nstderr ({}):\n{}",
        capture.stdout().terminal_description(),
        String::from_utf8_lossy(capture.stdout().bytes()),
        capture.stderr().terminal_description(),
        String::from_utf8_lossy(capture.stderr().bytes()),
    )
}

/// Omitting `rstest` fails with the actionable diagnostic, not a bare import.
#[test]
fn missing_rstest_fixture_reports_the_actionable_diagnostic() -> io::Result<()> {
    preparation::ensure()?;
    let environment = support::child_environment()?;
    let mut command = support::fixture_command(&environment, MISSING_RSTEST, &["--no-run"]);
    let capture =
        nested_cargo::run_bounded_capture(&mut command, support::RUN_TIMEOUT, usize::MAX)?;
    let Some(stderr_bytes) = capture.stderr().complete_bytes() else {
        return Err(io::Error::other(format!(
            "missing-rstest stderr was incomplete ({}); {}",
            capture.stderr().terminal_description(),
            child_output(&capture),
        )));
    };
    let stderr = String::from_utf8_lossy(stderr_bytes);
    // rustc wraps long diagnostics at the terminal width; collapse the
    // continuation whitespace so a phrase assertion cannot depend on where it
    // broke.
    let normalized = stderr.split_whitespace().collect::<Vec<_>>().join(" ");
    // The suggested version follows the workspace requirement, so a bump that
    // forgets the diagnostic fails here rather than leaving a stale example.
    let workspace = support::read_workspace_manifest()?;
    let requirement = support::workspace_requirement(&workspace, "rstest").ok_or_else(|| {
        io::Error::other("the workspace must state a version requirement for rstest")
    })?;
    let expected_fix = format!("`rstest = \"{requirement}\"`");

    assert!(
        !capture.child().succeeded(),
        "the missing-rstest fixture must fail to compile:\n{stderr}"
    );
    assert!(
        normalized.contains("rstest-bdd[E003]"),
        "the failure must carry the actionable diagnostic:\n{stderr}"
    );
    assert!(
        normalized.contains("not a direct dependency"),
        "the diagnostic must name the missing dependency:\n{stderr}"
    );
    assert!(
        normalized.contains(&expected_fix),
        "the diagnostic must show the manifest fix `{expected_fix}`:\n{stderr}"
    );
    assert!(
        !normalized.contains("unresolved import"),
        "the diagnostic must replace the bare unresolved-import error:\n{stderr}"
    );
    Ok(())
}

/// The dependencies the prelude fixture must declare, and no others.
const PRELUDE_DEPENDENCIES: &[&str] = &["rstest", "rstest-bdd"];

/// The dependencies the renamed fixture must declare, and no others.
const RENAMED_DEPENDENCIES: &[&str] = &["my_rstest", "rstest-bdd"];

/// The dependencies the compile-fail fixture must declare, and no others.
const MISSING_DEPENDENCIES: &[&str] = &["rstest-bdd"];

/// Compile and run the callable target in the manifest that omits `rstest`.
///
/// The ordinary target's compile failure is asserted separately; this one
/// proves the callable path does not need `rstest`, not merely that the unit
/// resolver suppresses the finding.
#[test]
fn missing_rstest_fixture_compiles_and_runs_a_callable_scenario() -> io::Result<()> {
    preparation::ensure()?;
    let environment = support::child_environment()?;
    let mut command =
        support::fixture_command(&environment, MISSING_RSTEST, &["--test", "callable"]);
    let capture =
        nested_cargo::run_bounded_capture(&mut command, support::RUN_TIMEOUT, usize::MAX)?;
    let Some(stderr_bytes) = capture.stderr().complete_bytes() else {
        return Err(io::Error::other(format!(
            "callable stderr was incomplete ({}); {}",
            capture.stderr().terminal_description(),
            child_output(&capture),
        )));
    };
    let Some(stdout_bytes) = capture.stdout().complete_bytes() else {
        return Err(io::Error::other(format!(
            "callable stdout was incomplete ({}); {}",
            capture.stdout().terminal_description(),
            child_output(&capture),
        )));
    };
    let stderr = String::from_utf8_lossy(stderr_bytes);
    let normalized = stderr.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        !normalized.contains("rstest-bdd[E003]"),
        "callable emission must not report the missing-`rstest` diagnostic:\n{stderr}"
    );
    assert!(
        capture.child().succeeded(),
        "the callable scenario in the missing-rstest fixture must build and run:\nstdout:\n{}\nstderr:\n{stderr}",
        String::from_utf8_lossy(stdout_bytes),
    );
    Ok(())
}

/// Each fixture declares exactly the dependencies its claim requires.
///
/// An exact set comparison is the honest assertion: a `does not contain` check
/// alone would pass on an unread or empty manifest, and the alias claim proves
/// nothing if a canonical `rstest` entry also exists.
#[rstest::rstest]
#[case::prelude_only(PRELUDE_ONLY, PRELUDE_DEPENDENCIES)]
#[case::renamed_rstest(RENAMED_RSTEST, RENAMED_DEPENDENCIES)]
#[case::missing_rstest(MISSING_RSTEST, MISSING_DEPENDENCIES)]
fn fixture_declares_exactly_its_required_dependencies(
    #[case] fixture: Fixture,
    #[case] expected: &[&str],
) -> io::Result<()> {
    let manifest = support::read_manifest(fixture)?;
    let declared = support::declared_dependencies(&manifest);
    assert_eq!(
        declared, expected,
        "{fixture} must declare exactly the dependencies its claim requires",
    );
    Ok(())
}

/// Each fixture's `rstest` requirement is the workspace's, not a new literal.
///
/// R-11's mitigation asks the fixtures to derive their requirement from
/// `[workspace.dependencies]`. A standalone fixture opts out of the workspace,
/// so `rstest.workspace = true` cannot resolve there; the equality is asserted
/// here instead. A workspace bump that forgets a fixture therefore fails this
/// test rather than leaving two literals to drift.
#[rstest::rstest]
#[case::prelude_only(PRELUDE_ONLY, "rstest")]
#[case::renamed_rstest(RENAMED_RSTEST, "my_rstest")]
fn fixture_takes_its_rstest_requirement_from_the_workspace(
    #[case] fixture: Fixture,
    #[case] dependency: &str,
) -> io::Result<()> {
    let workspace = support::read_workspace_manifest()?;
    let manifest = support::read_manifest(fixture)?;
    let expected = support::workspace_requirement(&workspace, "rstest");
    assert!(
        expected.is_some(),
        "the workspace must state a version requirement for rstest",
    );
    assert_eq!(
        support::dependency_requirement(&manifest, "dev-dependencies", dependency),
        expected,
        "{fixture} must state the workspace's `{dependency}` requirement",
    );
    Ok(())
}

/// The negative control: the same reading finds the macros crate where it is
/// really declared.
#[test]
fn macros_direct_fixture_declares_the_macros_crate() -> io::Result<()> {
    let manifest = support::read_manifest(MACROS_DIRECT)?;
    let declared = support::declared_dependencies(&manifest);
    assert!(
        declared.contains(&MACROS_CRATE),
        "the negative control must declare {MACROS_CRATE}; otherwise the prelude fixture's \
         assertion could not tell a correct manifest from an unread one. Declared: {declared:?}",
    );
    Ok(())
}

/// The prelude fixture's sources reach the prelude and nothing behind it.
///
/// The compiler already rejects a name that is not in the manifest, so this is
/// not a compile check; it pins the fixture's *intent*, so a later edit cannot
/// satisfy the manifest assertion by moving the imports somewhere the manifest
/// test does not read.
#[test]
fn prelude_only_fixture_imports_only_the_prelude() -> io::Result<()> {
    let source = support::read_test_source(PRELUDE_ONLY, "prelude.rs")?;
    assert!(
        source.contains("use rstest_bdd::prelude::*;"),
        "the prelude fixture must glob-import the prelude",
    );
    assert!(
        !source.contains("rstest_bdd_macros"),
        "the prelude fixture must not name the macro crate, directly or in prose",
    );
    Ok(())
}

/// Run one fixture's suite and report a failure with its captured output.
fn run_fixture(fixture: Fixture) -> io::Result<()> {
    preparation::ensure()?;
    let environment = support::child_environment()?;
    let mut command = support::fixture_command(&environment, fixture, &[]);
    let capture =
        nested_cargo::run_bounded_capture(&mut command, support::RUN_TIMEOUT, usize::MAX)?;
    if capture.child().succeeded() {
        return Ok(());
    }
    Err(io::Error::other(format!(
        "the {fixture} fixture failed:\n{}",
        child_output(&capture),
    )))
}
