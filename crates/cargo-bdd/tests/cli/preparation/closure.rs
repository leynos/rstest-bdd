//! The fixture's dependency closure, measured from the fixture itself.
//!
//! The family declares the packages it builds so its stamp vouches only for
//! those units. A hand-maintained list cannot stay honest at this size, so the
//! closure is read from the fixture's own resolved graph with `cargo tree`.

use std::time::Duration;

use eyre::{Context, Result};
use rstest_bdd_harness::nested_cargo;

use super::fixture_dir;

/// Bound on the live graph query when a timed CLI test has no cached graph.
///
/// The timed gate normally reads the record the preparation wrote, which is a
/// local file read. A miss under plain `cargo test` is resolved live: that
/// runner's lazy preparation is the documented behaviour, and the record's key
/// names the resolved toolchain, environment and specifications, so a hit
/// cannot stand in for a different compiler. A live query still takes the
/// shared package-cache lock, so it waits rather than fails while another
/// Cargo process holds it. `.config/nextest.toml` gives this binary 180 s, so the
/// preparation budget of twenty-five minutes would always lose: nextest would
/// kill the test first, and the captured child output that names the wait is
/// discarded with it.
///
/// Two minutes rather than the resolution time itself. Measured on the
/// development host against a warm fixture tree, the query took 50 s and then
/// 68 s — both times with no compile to do — because it sat behind the shared
/// package-cache lock; a 60 s bound there was too tight and killed a healthy
/// query. The time is spent waiting for another process, not resolving, so the
/// bound has to cover a queue position as well as the work.
///
/// This figure is also the whole gate's budget, not only the query's. A
/// live-resolution gate creates one [`nested_cargo::Deadline`] from it and charges
/// both halves of the live resolution — the tree query and the metadata
/// query — against it before handing back what is left for the two identity
/// probes. So a query that *succeeds* after 119 s leaves the probes a second
/// between them rather than a fresh minute each: a probe with no time left is
/// refused by name, and the test reports that refusal instead of being killed
/// by the runner. A cache hit is a local file read and spends none of it.
///
/// The stamp read and the witness that follow the probes are local filesystem
/// work and are not charged. A query that spends the whole two minutes reports
/// its own timeout, with the reason, before the runner's 180 s period expires.
///
/// The named preparation test does not use this bound; it has its own period
/// and passes [`nested_cargo::PREPARATION_COMMAND_TIMEOUT`] instead, because
/// it resolves the graph the timed tests will read.
pub(super) const TIMED_GRAPH_QUERY_TIMEOUT: Duration = Duration::from_secs(120);

/// What to do when the offline graph query fails.
///
/// The query runs before any preparation, so it cannot fetch (a timed
/// assertion must do no network I/O) and nothing it could run first would have
/// warmed the cache. On a host whose package cache lacks the fixture's
/// dependencies it fails with a bare resolution error; this names the
/// remedy, which fetches the locked dependencies of every fixture.
pub(super) const COLD_CACHE_REMEDY: &str = "If the Cargo package cache does not hold the fixture's \
     dependencies, the offline query cannot resolve them: run `make prefetch-fixture-deps`, \
     then `make prepare-nested-fixtures`. A relative `CARGO_HOME` names a different directory \
     from each working directory, so the fetch would warm a cache this query never reads: \
     use an absolute one.";

/// Build the `cargo tree` command in the fixture build's environment.
///
/// Split from the query so a regression can assert the environment the query
/// is given without spawning Cargo. The child starts from an empty environment
/// and receives exactly the filtered fixture environment, so a `CARGO_HOME`,
/// registry setting or toolchain override the build is given also applies to
/// this query. `--frozen` is set before `apply_to`, so no environment variable
/// can revoke the offline resolution.
pub(super) fn closure_command(environment: &nested_cargo::NestedCargoEnv) -> std::process::Command {
    let fixture = fixture_dir();
    // The Cargo that resolves the graph has to be the one the fixture build
    // runs, and that is `env!("CARGO")` rather than a `PATH` lookup: a host
    // with several toolchains would otherwise measure one Cargo's resolution
    // and hand the result to another's build.
    let mut command = std::process::Command::new(env!("CARGO"));
    command
        .args(["tree", "--prefix", "none", "--frozen"])
        .current_dir(&fixture);
    // The fixture build's own environment, not this process's. The query has
    // to resolve the graph the nested build resolves, and a `CARGO_HOME`,
    // registry setting or toolchain override the build is given changes that
    // graph without changing anything the test process can see.
    environment.apply_to(&mut command);
    command
}

/// The workspace crates preparing this fixture compiles.
///
/// Preparing this family builds them, so its stamp has to vouch for their
/// units: Cargo rebuilds a dependency whose fingerprint record is gone, and it
/// would do so inside whichever timed assertion ran next. They are outside
/// `FIXTURE_PACKAGE`, so declaring the fixture alone leaves them filtered out
/// of both the recorded and the present name lists, where an evicted record
/// then compares equal to itself and passes the gate.
///
/// The list is the fixture's *whole* dependency closure — not only the two
/// crates its manifest names, and not only its path dependencies. `rstest-bdd`
/// depends on `rstest-bdd-patterns` and `rstest-bdd-policy`, and
/// `rstest-bdd-macros` on those two and `rstest-bdd-harness`, so one build also
/// compiles four workspace crates the manifest never mentions. Beyond those, the
/// build compiles its registry dependencies — `inventory`, `serial_test` and
/// their trees — into the same profile, and a registry crate's units are exactly
/// as evictable as a path crate's even though its sources cannot change. Naming
/// only the path edges left those units filtered out of both lists, so removing
/// one of their fingerprint records compared equal to itself and passed.
///
/// Measured from the fixture's own graph rather than restated here. A
/// handwritten list cannot stay honest at this size: the fixture resolves to
/// well over a hundred registry packages, and the set differs by target triple,
/// so a constant would be both unmaintainable and wrong on at least one lane.
/// `cargo tree` reads the fixture's manifest and lockfile and applies the host's
/// own target filtering, which is the same selection the nested build makes.
///
/// # Errors
///
/// Returns the resolution error when the fixture graph cannot be read, and names
/// the output when the fixture resolves to no package at all. An empty list is
/// not returned: an empty `owned_packages` means "this family claims the whole
/// profile", which is exactly what this family must not do.
///
/// `environment` is the fixture build's, so the query and the build cannot
/// disagree about which graph they resolve.
///
/// `timeout` is the caller's, because the two callers are not in the same
/// position: the named preparation test owns its own period, while a timed
/// assertion has 180 s and already spends part of it on the gate. See
/// [`TIMED_GRAPH_QUERY_TIMEOUT`].
/// The environment variable a regression sets to record and refuse queries.
///
/// The value is a file path. Each attempted graph query appends its name to the
/// file and returns an error instead of spawning Cargo, which lets a
/// child-process regression prove that no query ran on a record hit.
pub(super) const QUERY_SEAM_KEY: &str = "RSTEST_BDD_GRAPH_QUERY_SEAM";

/// Record and refuse a live graph resolution when the regression seam is present.
pub(super) fn seam_refusal(
    environment: &nested_cargo::NestedCargoEnv,
    query: &str,
) -> Option<eyre::Report> {
    let path = environment.get(QUERY_SEAM_KEY)?;
    let line = format!("{query}\n");
    let written = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(std::path::Path::new(path))
        .and_then(|mut file| std::io::Write::write_all(&mut file, line.as_bytes()));
    match written {
        Ok(()) => Some(eyre::eyre!(
            "the graph query seam refused the {query} query"
        )),
        Err(error) => Some(eyre::eyre!(
            "the graph query seam could not record the {query} query: {error}"
        )),
    }
}

pub(super) fn fixture_dependency_closure(
    environment: &nested_cargo::NestedCargoEnv,
    timeout: Duration,
) -> Result<Vec<String>> {
    let fixture = fixture_dir();
    let mut command = closure_command(environment);
    // Bounded because `cargo tree` takes the package-cache lock, so it can
    // wait behind another process rather than fail, and a stall should name
    // itself instead of hanging the test. `--offline` stays: the fixture
    // commits its lockfile, so resolution needs no registry, and a probe that
    // reached one would turn a registry hiccup into a broken-graph report.
    let capture = nested_cargo::run_bounded_capture(&mut command, timeout, usize::MAX)
        .wrap_err_with(|| format!("resolving the fixture graph in {}", fixture.display()))?;
    let combined = || {
        format!(
            "stdout ({}):\n{}\nstderr ({}):\n{}",
            capture.stdout().terminal_description(),
            String::from_utf8_lossy(capture.stdout().bytes()),
            capture.stderr().terminal_description(),
            String::from_utf8_lossy(capture.stderr().bytes())
        )
    };
    let Some(status) = capture.child().exit_status() else {
        return Err(eyre::eyre!(
            "`cargo tree` did not exit for the CLI fixture:\n{}\n{COLD_CACHE_REMEDY}",
            combined()
        ));
    };
    if !status.success() {
        return Err(eyre::eyre!(
            "`cargo tree` failed for the CLI fixture:\n{}\n{COLD_CACHE_REMEDY}",
            combined()
        ));
    }
    let Some(stdout) = capture.stdout().complete_bytes() else {
        return Err(eyre::eyre!(
            "`cargo tree` for the CLI fixture produced incomplete stdout ({}):\n{}\n{COLD_CACHE_REMEDY}",
            capture.stdout().terminal_description(),
            combined()
        ));
    };
    let text = String::from_utf8_lossy(stdout);
    let mut names: Vec<String> = text
        .lines()
        // `cargo tree --prefix none` prints one package per line as
        // `<name> v<version>` followed by a path or `(proc-macro)` marker. A
        // continued or repeated entry (`(*)`) still leads with the name, so the
        // first token is the name in every form. Blank lines are separators.
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_owned)
        .collect();
    names.sort();
    names.dedup();
    if names.is_empty() {
        return Err(eyre::eyre!(
            "the CLI fixture resolved to no package; its output was:\n{}",
            combined()
        ));
    }
    Ok(names)
}
