//! Production warm-up and timed-reader reuse.
//!
//! These cases drive `load_or_refresh`, the function the Nextest preparation
//! test and every timed reader call. A fake live resolver proves the second
//! warm-up and the timed consumer never spawn a package-resolving Cargo.

use std::time::Duration;

use rstest::rstest;
use rstest_bdd_harness::nested_cargo;

use super::{
    super::{FixtureGraph, load_or_refresh_with},
    graph,
    inputs_with_target,
    names,
    scratch,
};
use crate::preparation::{
    budget::{Budget, Inputs, timed_preparation_with},
    closure::TIMED_GRAPH_QUERY_TIMEOUT,
    graph_cache::{GraphQueries, resolve_live_with},
    ownership::{REQUIRED_DEPENDENCIES, declaration_is_covered, fixture_graph_from_with},
    preparation_graph,
};

/// The real family inputs, with the record directory supplied by the case.
///
/// # Errors
///
/// As [`inputs_with_target`] and [`crate::preparation::family_inputs`].
fn scratch_inputs(scratch: &tempfile::TempDir) -> eyre::Result<Inputs> {
    let (environment, _fallback, _) = inputs_with_target(None)?;
    Ok((
        environment,
        scratch.path().to_path_buf(),
        crate::preparation::family_inputs()?,
    ))
}

/// A live resolver that fails the case when a current record was not reused.
fn refuse_resolution(
    _environment: &nested_cargo::NestedCargoEnv,
    _budget: Budget,
) -> eyre::Result<FixtureGraph> {
    panic!("a current record must be admitted without resolving the graph")
}

#[rstest]
fn the_production_warmup_reuses_its_record_for_a_timed_reader(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // The Nextest warm-up and every timed reader call `load_or_refresh`. A
    // cold call publishes the graph under the real family hash; the second
    // warm-up and the timed reader must then admit it with resolution
    // disabled, which is the path the accepted coding plan asks the regression
    // to drive.
    let scratch = scratch?;
    let inputs = scratch_inputs(&scratch)?;
    let budget = Budget::starting_now(Duration::from_secs(60));

    let cold = load_or_refresh_with(&inputs, budget, false, |_, _| Ok(graph(&["rstest-bdd"])))?;
    assert_eq!(
        names(&cold),
        ["rstest-bdd"],
        "the cold warm-up must publish the graph it resolved"
    );
    let warmup = load_or_refresh_with(&inputs, budget, false, refuse_resolution)?;
    assert_eq!(
        names(&warmup),
        ["rstest-bdd"],
        "the second warm-up must reuse the published record"
    );
    let timed = load_or_refresh_with(&inputs, budget, true, refuse_resolution)?;
    assert_eq!(
        names(&timed),
        ["rstest-bdd"],
        "the timed reader must reuse the published record"
    );
    Ok(())
}

#[rstest]
fn the_timed_consumer_reuses_the_record_without_resolving(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // `timed_preparation_with` is the composition every timed CLI test reaches
    // through `ensure_cli_prepared`. Driving it with an acquisition that
    // refuses resolution proves the consumer path reads the record the cold
    // warm-up published, not the loader in isolation.
    let scratch = scratch?;
    let inputs = scratch_inputs(&scratch)?;
    let budget = Budget::starting_now(Duration::from_secs(60));

    let (_described, cold) = timed_preparation_with(inputs.clone(), budget, |inputs, budget| {
        load_or_refresh_with(inputs, budget, false, |_, _| Ok(graph(&["rstest-bdd"])))
    })?;
    assert_eq!(
        names(&cold),
        ["rstest-bdd"],
        "the cold consumer must publish the graph it resolved"
    );

    let (_described, timed) = timed_preparation_with(inputs, budget, |inputs, budget| {
        load_or_refresh_with(inputs, budget, true, refuse_resolution)
    })?;
    assert_eq!(
        names(&timed),
        ["rstest-bdd"],
        "the timed consumer must reuse the published record without resolving"
    );
    Ok(())
}

#[rstest]
fn the_ownership_consumer_admits_the_record_with_no_query_time_left(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // `fixture_graph_from` is the admission half of the function the ownership
    // case runs, so this drives the consumer itself rather than the loader it
    // happens to share with the gate. The deadline is already spent: a hit is
    // still admitted, while a miss is refused before Cargo starts, so only a
    // record read can let either runner decision return a graph.
    let scratch = scratch?;
    let inputs = scratch_inputs(&scratch)?;
    load_or_refresh_with(
        &inputs,
        Budget::starting_now(Duration::from_secs(60)),
        false,
        |_, _| Ok(graph(&["rstest-bdd"])),
    )?;

    // The seam proves no query runs; the deadline leaves room for the key's
    // identity probes, which the timed operation also charges.
    for under_nextest in [false, true] {
        let mut queries = RefusingQueries { calls: Vec::new() };
        let reused = fixture_graph_from_with(
            &inputs,
            nested_cargo::Deadline::starting_now(Duration::from_secs(60)),
            under_nextest,
            &mut queries,
        )?;
        assert!(
            queries.calls.is_empty(),
            "a hit must answer without querying Cargo (under_nextest = {under_nextest})"
        );
        assert_eq!(
            names(&reused),
            ["rstest-bdd"],
            "the ownership consumer must read the record with no query budget \
             (under_nextest = {under_nextest})"
        );
    }
    Ok(())
}

#[rstest]
fn the_warmup_admits_the_record_with_no_query_time_left(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // `preparation_graph` is the warm-up's own step inside
    // `nested_fixture_preparation`. Publishing through the seam and then
    // calling it with a spent budget proves the warm-up admits the record it
    // wrote instead of resolving the graph again; a miss is refused before
    // Cargo starts.
    let scratch = scratch?;
    let inputs = scratch_inputs(&scratch)?;
    load_or_refresh_with(
        &inputs,
        Budget::starting_now(Duration::from_secs(60)),
        false,
        |_, _| Ok(graph(&["rstest-bdd"])),
    )?;

    let no_query_time = Budget {
        deadline: nested_cargo::Deadline::starting_now(Duration::from_secs(60)),
        query_limit: Duration::ZERO,
    };
    let reused = preparation_graph(&inputs, no_query_time)?;
    assert_eq!(
        names(&reused),
        ["rstest-bdd"],
        "the warm-up must read the record with no query budget"
    );
    Ok(())
}

/// A query seam that records which queries ran and answers with a packed graph.
struct RecordingQueries {
    calls: Vec<&'static str>,
    closure: Vec<String>,
    metadata: String,
}

impl GraphQueries for RecordingQueries {
    fn closure(
        &mut self,
        _environment: &nested_cargo::NestedCargoEnv,
        _timeout: Duration,
    ) -> eyre::Result<Vec<String>> {
        self.calls.push("closure");
        Ok(self.closure.clone())
    }

    fn metadata(
        &mut self,
        _environment: &nested_cargo::NestedCargoEnv,
        _timeout: Duration,
    ) -> eyre::Result<String> {
        self.calls.push("metadata");
        Ok(self.metadata.clone())
    }
}

/// A query seam that refuses to answer, recording any invocation.
struct RefusingQueries {
    calls: Vec<&'static str>,
}

impl GraphQueries for RefusingQueries {
    fn closure(
        &mut self,
        _environment: &nested_cargo::NestedCargoEnv,
        _timeout: Duration,
    ) -> eyre::Result<Vec<String>> {
        self.calls.push("closure");
        Err(eyre::eyre!("the timed consumer must not query Cargo"))
    }

    fn metadata(
        &mut self,
        _environment: &nested_cargo::NestedCargoEnv,
        _timeout: Duration,
    ) -> eyre::Result<String> {
        self.calls.push("metadata");
        Err(eyre::eyre!("the timed consumer must not query Cargo"))
    }
}

#[rstest]
fn the_timed_ownership_consumer_reads_the_warmups_record_without_querying(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // The recording seam proves the warm-up runs both queries through the real
    // live-resolution composition; the refusing seam then drives the ownership
    // consumer's admission function and the real declaration comparison. A hit
    // answers both without invoking the seam, and a miss fails at the seam
    // instead of spawning Cargo.
    let scratch = scratch?;
    let inputs = scratch_inputs(&scratch)?;
    let FixtureGraph {
        closure,
        metadata_json,
        ..
    } = graph(REQUIRED_DEPENDENCIES);
    let mut warm = RecordingQueries {
        calls: Vec::new(),
        closure,
        metadata: metadata_json,
    };
    load_or_refresh_with(
        &inputs,
        Budget::starting_now(Duration::from_secs(60)),
        false,
        |environment, budget| resolve_live_with(environment, budget, &mut warm),
    )?;
    assert_eq!(
        warm.calls,
        ["closure", "metadata"],
        "the warm-up must run both graph queries through the seam"
    );

    let mut cold = RefusingQueries { calls: Vec::new() };
    let deadline = nested_cargo::Deadline::starting_now(TIMED_GRAPH_QUERY_TIMEOUT);
    let consumer = fixture_graph_from_with(&inputs, deadline, true, &mut cold)?;
    assert!(
        cold.calls.is_empty(),
        "the timed consumer must read the record without querying Cargo"
    );
    declaration_is_covered(&consumer)
}

#[rstest]
fn the_real_ownership_test_reads_the_record_in_a_child_process(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // The parent publishes a record under a scratch target root, then runs the
    // real ownership test in a child copy of this binary with NEXTEST_RUN_ID
    // set. A miss under that runner refuses by name before spawning Cargo, so
    // the child can only pass by reading the record.
    let scratch = scratch?;
    let target_root = scratch.path().join("target");
    let mut variables: Vec<(std::ffi::OsString, std::ffi::OsString)> =
        std::env::vars_os().collect();
    variables.retain(|(key, _)| {
        key != "CARGO_TARGET_DIR"
            && key != "NEXTEST"
            && key != "NEXTEST_RUN_ID"
            && key != crate::preparation::closure::QUERY_SEAM_KEY
    });
    variables.push((
        std::ffi::OsString::from("CARGO_TARGET_DIR"),
        target_root.as_os_str().to_owned(),
    ));
    variables.push((
        std::ffi::OsString::from("NEXTEST_RUN_ID"),
        "graph-cache-child".into(),
    ));
    let seam = scratch.path().join("queries");
    variables.push((
        std::ffi::OsString::from(crate::preparation::closure::QUERY_SEAM_KEY),
        seam.as_os_str().to_owned(),
    ));
    let environment = crate::cli_child_environment(variables.clone())?;
    let root = environment
        .target_directory()?
        .ok_or_else(|| eyre::eyre!("the child environment must define CARGO_TARGET_DIR"))?;
    let inputs: Inputs = (environment, root, crate::preparation::family_inputs()?);
    load_or_refresh_with(
        &inputs,
        Budget::starting_now(Duration::from_secs(60)),
        false,
        |_, _| Ok(graph(REQUIRED_DEPENDENCIES)),
    )?;

    let output = std::process::Command::new(std::env::current_exe()?)
        .args([
            "--exact",
            "preparation::ownership::the_declaration_covers_the_fixtures_workspace_dependencies",
            "--nocapture",
        ])
        .envs(variables)
        .output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "the child ownership test must read the prepared record; stdout:\n{}\nstderr:\n{}",
        stdout,
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        stdout.contains(
            "preparation::ownership::the_declaration_covers_the_fixtures_workspace_dependencies"
        ),
        "the named ownership test must have run: {stdout}"
    );
    assert!(
        stdout.contains("test result: ok"),
        "the child test binary must report a passing run: {stdout}"
    );
    assert!(
        !seam.exists(),
        "the child must not query Cargo; the seam recorded: {:?}",
        std::fs::read_to_string(&seam).unwrap_or_default()
    );
    Ok(())
}
