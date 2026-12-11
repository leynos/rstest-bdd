//! Preparation of the Tokio harness trybuild build tree.
//!
//! `tokio_macro_fixtures_compile` drives `trybuild` against a generated crate
//! whose dependency graph includes `rstest-bdd`, `rstest-bdd-macros`, `tokio`
//! and the macro crates behind them. On a cold target directory — a clean
//! checkout, an evicted cache, or the coverage lane's fresh target — that graph
//! is compiled inside the timed test's own deadline, which is the failure mode
//! issue 910 records.
//!
//! The graph is compiled here instead, by the `nested_fixture_preparation`
//! test that `.config/nextest.toml` schedules first with a budget of its own.
//! The timed test gates on the stamp this writes, so a run that skipped the
//! preparation fails immediately naming the preparation command rather than
//! spending its deadline on a cold build.
//!
//! The same preparation compiles the two test-mode sources into a sibling
//! target that the family's stamp also records. Naming it in the tree's
//! artefact directories is what makes an eviction refuse admission — and the
//! unconditional preparation run its closure again — instead of letting the
//! timed assertion rebuild the graph inside its deadline. The target is
//! outside the shared trybuild tree, so a sibling family's stamp is untouched,
//! and outside the workspace target, so the nested-rebuild suite's
//! `cargo clean -p` cannot evict it.

use std::io;

use rstest_bdd_harness::{
    macrotest_support::{TrybuildTree, reject_trybuild_filter},
    nested_cargo::{self, PreparationSummary},
};

use super::stage_trybuild_support_files;

/// Stable family name for this crate's prepared tree.
const FAMILY: &str = "trybuild-harness-tokio";

/// Subdirectory of the shared trybuild root holding the generated crate.
///
/// `trybuild` names the generated project after the source manifest's package,
/// so this must match [`env!("CARGO_PKG_NAME")`].
const TARGET_SUBDIR: &str = "rstest-bdd-harness-tokio";

/// Compile-pass fixture that gives the generated crate a bin target.
///
/// The generated crate's dependency graph comes from this crate's manifest, not
/// from which fixtures are queued, so one existing compile-pass fixture warms
/// everything the timed run needs and leaves every fixture under test, every
/// `.stderr` snapshot and every `.expanded.rs` snapshot untouched.
const PROBE: &str = "tests/fixtures_macros/scenario_attributes_tokio.rs";

/// A compile-fail fixture, probed only to warm check mode.
///
/// The point is that `trybuild` *checks* it rather than builds it, which
/// populates the metadata graph that a `check`-mode timed case needs and leaves
/// it warm. That is a weaker assertion than it may look: `compile_fail` still
/// requires the fixture to fail to compile and, because a `.stderr` snapshot
/// sits beside it, still compares that snapshot. A probe whose snapshot drifted
/// therefore fails the preparation rather than quietly warming nothing — which
/// is the right place for it to fail, since a warm graph proven by a fixture
/// that no longer rejects the way it used to is not evidence the timed case can
/// trust.
const COMPILE_FAIL_PROBE: &str = "tests/fixtures_macros/scenario_harness_tokio_async_rejected.rs";

/// Name of the target the test-mode check compiles into.
///
/// The sibling-target rule resolves this beside the shared trybuild root, so
/// the timed case and the family's stamp describe `<target>/tests/<name>`
/// without either spelling the workspace target's layout.
const CHECK_TARGET_NAME: &str = "generated-check";

/// The trybuild tree this test binary prepares.
pub(super) fn tree() -> TrybuildTree {
    TrybuildTree::new(
        super::crate_root().as_path(),
        TARGET_SUBDIR,
        FAMILY,
        variant(),
    )
    .vouching_for_sibling_target(CHECK_TARGET_NAME)
}

/// The generated crate's directory under the shared trybuild root.
pub(super) fn generated_crate_root() -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    tree().generated_crate_root()
}

/// The target the generated test-mode sources compile into.
///
/// This is the sibling target the family's stamp also vouches for, so the
/// timed check and the admission gate name the same directory.
pub(super) fn check_target_root() -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    let Some(root) = tree().sibling_target_root()? else {
        return Err(
            std::io::Error::other("the Tokio trybuild tree declares no sibling target").into(),
        );
    };
    Ok(root)
}

/// The feature selection this binary was built with.
///
/// `trybuild` propagates the running test binary's enabled features to the
/// generated crate, so a different selection is a different build graph. This
/// crate declares no features of its own, but recording the label keeps the
/// stamp honest if one is ever added.
fn variant() -> String { "no-features".to_owned() }

/// Stage support files, compile the probes, and warm the test-mode target.
///
/// Staging runs first because the probe's `#[scenario(path = "...")]` resolves
/// its feature file against the generated crate's manifest directory, exactly
/// as the timed test requires.
///
/// This is also the lazy path the timed test takes under plain `cargo test`,
/// so preparation and assertion cannot drift apart.
pub(super) fn prepare() -> io::Result<PreparationSummary> {
    // A `trybuild=` argument would drop one or both probes, warm part of the
    // graph, and still leave this closure writing the complete stamp. Refusing
    // here rather than at the gate keeps a filtered assertion working over an
    // already-prepared tree, which is accepted at the stamp before reaching
    // this closure.
    reject_trybuild_filter()?;
    stage_trybuild_support_files().map_err(|error| io::Error::other(error.to_string()))?;
    // Two `TestCases`, not one. `trybuild` builds a `pass` fixture and checks a
    // `compile_fail` fixture differently: build mode needs the linked
    // dependency graph, check mode needs only metadata, so the two modes warm
    // different halves of the target directory. A single `TestCases` holding
    // both probes would select one mode and leave the other cold for the timed
    // case. The pass probe keeps its own object; the compile-fail probe gets a
    // separate one.
    let pass_probe = trybuild::TestCases::new();
    pass_probe.pass(PROBE);
    drop(pass_probe);
    let compile_fail_probe = trybuild::TestCases::new();
    compile_fail_probe.compile_fail(COMPILE_FAIL_PROBE);
    drop(compile_fail_probe);
    // Warm the target the test-mode assertion compiles into, so that assertion
    // never folds a cold build of the generated crate's graph into its own
    // deadline. Running the same checks here also proves the graph usable
    // before the timed test is admitted, and the stamp written afterwards
    // records those outputs, so an eviction refuses admission instead of
    // reaching the assertion.
    let generated_root =
        generated_crate_root().map_err(|error| io::Error::other(error.to_string()))?;
    super::compile_generated_test_mode(&generated_root, nested_cargo::PREPARATION_COMMAND_TIMEOUT)
        .map_err(|error| io::Error::other(error.to_string()))?;
    // `trybuild` streams its nested Cargo's output to this process's own
    // streams, so the unit count cannot be captured here. The preparation log
    // still records the elapsed time, which is the figure the timeout budget is
    // sized from.
    Ok(PreparationSummary::default())
}

/// Compile the generated crate and its dependency graph before the timed cases.
#[test]
#[serial_test::serial]
fn nested_fixture_preparation() {
    tree().prepare_now(prepare).expect(concat!(
        "the Tokio harness trybuild tree and its test-mode graph should prepare; ",
        "the probes are a compile-pass and a compile-fail fixture",
    ));
}
