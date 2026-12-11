//! The CLI fixture's resolved graph, cached for the timed tests.
//!
//! `cargo tree` and `cargo metadata` both take the shared package-cache lock.
//! On a development host where several agents compile at once that lock can be
//! held far longer than the `cargo-bdd::cli` binary's 180 s nextest period, so
//! a timed assertion that spawns either command can be killed while the
//! fixture itself is perfectly resolvable. The preparation test resolves both
//! once, under its own budget, and stores them here; the timed tests read the
//! record instead of spawning a package-resolving Cargo.
//!
//! The record is keyed by the family's build input hash — the same hash the
//! preparation stamp records — together with the target selection the graph
//! queries used. A fixture, workspace or Cargo configuration edit, or a
//! `CARGO_BUILD_TARGET` change, therefore makes it stale rather than letting
//! an older graph speak for newer inputs. It lives under the target root, so
//! evicting that directory evicts the record together with the artefacts it
//! describes and the next successful preparation writes it again.
//!
//! A miss is not repaired by a timed assertion under nextest: the assertion
//! refuses with the preparation command, exactly as a missing stamp does.
//! Under plain `cargo test`, where lazy preparation is the documented
//! behaviour, the miss resolves the graph live and stores the result.

use std::{
    io,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use camino::{Utf8Path, Utf8PathBuf};
use cap_std::{ambient_authority, fs_utf8::Dir};
use eyre::{Context, Result};
use rstest_bdd_harness::nested_cargo;
use serde::{Deserialize, Serialize};

use super::{
    budget::{Budget, Inputs},
    closure::{COLD_CACHE_REMEDY, fixture_dependency_closure},
    fixture_dir,
};

/// The file the record is stored in, below the target root.
///
/// The `rstest-bdd-` infix keeps it apart from Cargo's own entries without
/// colliding with the build stamp's `.rstest-bdd-prepared` suffix.
const GRAPH_FILE: &str = ".cargo-bdd-cli.rstest-bdd-graph.json";

/// The record's own format version.
///
/// A record written in an older shape is a miss rather than a parse failure:
/// the next preparation rewrites it.
const FORMAT_VERSION: u32 = 1;

/// Distinguishes temporary files written by threads of one process.
///
/// Plain `cargo test` runs the cases of a binary on several threads, and two
/// of them can miss and resolve the graph at once. A temporary name carrying
/// only the process id would then have them truncate each other's file and
/// race the rename; the counter gives each write its own sibling.
static TEMPORARY_WRITES: AtomicU64 = AtomicU64::new(0);

/// The graph evidence the timed tests read.
#[derive(Debug, Clone)]
pub(super) struct FixtureGraph {
    /// The packages the fixture's tree resolves to, as `cargo tree` names them.
    closure: Vec<String>,
    /// The raw `cargo metadata --format-version 1` output.
    metadata_json: String,
}

impl FixtureGraph {
    /// The tree's package names, in the order `cargo tree` printed them.
    #[must_use]
    pub(super) fn closure(&self) -> &[String] { &self.closure }

    /// Consume the graph and return its closure.
    #[must_use]
    pub(super) fn into_closure(self) -> Vec<String> { self.closure }

    /// Parse the cached independent metadata evidence.
    ///
    /// The evidence is read from the same record the closure comes from, but
    /// it was produced by a separate command: `cargo metadata` reports the
    /// resolved package graph, while the closure names what a build compiles.
    /// Keeping both lets the ownership regression compare the declaration
    /// against a graph it did not derive from the declaration itself.
    ///
    /// # Errors
    ///
    /// Returns the parse error when the record's metadata is not the JSON
    /// `cargo metadata` prints.
    pub(super) fn metadata(&self) -> Result<cargo_metadata::Metadata> {
        cargo_metadata::MetadataCommand::parse(&self.metadata_json)
            .map_err(|error| eyre::eyre!("the cached `cargo metadata` output must parse: {error}"))
    }
}

/// The on-disk record, with the inputs it was written for.
#[derive(Debug, Serialize, Deserialize)]
struct GraphRecord {
    /// The record shape, so a future change can retire an old file.
    format: u32,
    /// The admission key: the family input hash and target selection.
    inputs: String,
    /// The fixture's tree closure, as `cargo tree` printed it.
    closure: Vec<String>,
    /// The raw `cargo metadata` output.
    metadata_json: String,
}

/// Load the record written for `key`, or `None` when it is absent or stale.
///
/// A record whose key or format does not match is treated as absent, not as a
/// failure: the next preparation rewrites it. A file that exists but cannot be
/// read or parsed is an error, because reading it as absent would silently
/// discard the evidence the timed tests were promised.
///
/// # Errors
///
/// Returns the read error when the target root or record cannot be read, and
/// the parse error when the record is not valid JSON.
pub(super) fn load(target_root: &Utf8Path, key: &str) -> Result<Option<FixtureGraph>> {
    let Some(record) = read_record(target_root)? else {
        return Ok(None);
    };
    if record.format != FORMAT_VERSION || record.inputs != key {
        return Ok(None);
    }
    Ok(Some(FixtureGraph {
        closure: record.closure,
        metadata_json: record.metadata_json,
    }))
}

/// Store `graph` as the record for `key`, replacing any previous record.
///
/// The record is written to a temporary sibling and renamed into place, so a
/// killed preparation never leaves a half-written graph that the timed tests
/// would read as current.
///
/// # Errors
///
/// Returns the serialization error, and the error from creating the target
/// root, writing the temporary file or renaming it into place.
pub(super) fn store(target_root: &Utf8Path, key: &str, graph: &FixtureGraph) -> Result<()> {
    let record = GraphRecord {
        format: FORMAT_VERSION,
        inputs: key.to_owned(),
        closure: graph.closure.clone(),
        metadata_json: graph.metadata_json.clone(),
    };
    let json = serde_json::to_vec(&record).wrap_err("the fixture graph record must serialize")?;
    Dir::create_ambient_dir_all(target_root, ambient_authority())
        .wrap_err_with(|| format!("creating the CLI fixture target root {target_root}"))?;
    let directory = Dir::open_ambient_dir(target_root, ambient_authority())
        .wrap_err_with(|| format!("opening the CLI fixture target root {target_root}"))?;
    let write = TEMPORARY_WRITES.fetch_add(1, Ordering::Relaxed);
    let temporary = format!("{GRAPH_FILE}.{}.{write}.tmp", std::process::id());
    directory
        .write(&temporary, &json)
        .wrap_err_with(|| format!("writing the fixture graph in {target_root}"))?;
    directory
        .rename(&temporary, &directory, GRAPH_FILE)
        .wrap_err_with(|| format!("installing the fixture graph in {target_root}"))?;
    Ok(())
}

/// Resolve both halves of the graph with live, bounded Cargo commands.
///
/// `budget` is shared by the two commands: the second is capped by what the
/// first left, so their sum cannot outlast the caller's deadline. The
/// preparation test passes its own generous budget; the lazy `cargo test` path
/// passes the timed gate's.
///
/// # Errors
///
/// Returns the deadline's refusal when no budget is left for a command, and
/// either query's resolution or subprocess error.
pub(super) fn resolve_live(
    environment: &nested_cargo::NestedCargoEnv,
    budget: Budget,
) -> Result<FixtureGraph> {
    let closure_bound = budget
        .deadline
        .cap(budget.query_limit, "the fixture dependency closure")?;
    let closure = fixture_dependency_closure(environment, closure_bound)?;
    let metadata_bound = budget
        .deadline
        .cap(budget.query_limit, "`cargo metadata` for the fixture")?;
    let metadata_json = metadata(environment, metadata_bound)?;
    Ok(FixtureGraph {
        closure,
        metadata_json,
    })
}

/// Admit the cached graph, resolving it only where lazy preparation is allowed.
///
/// Under nextest a miss is refused by name: a timed test running in its own
/// process cannot prepare without paying the cost the preparation exists to
/// keep out of it. Under plain `cargo test` the miss is resolved live and the
/// result stored, which keeps a bare `cargo test` usable.
///
/// `resolve` is supplied by the caller so a regression can prove the matched
/// path never runs it, without spawning a package-resolving Cargo.
///
/// # Errors
///
/// Returns the read or parse error from [`load`], the refusal when `under_nextest`
/// and no current record exists, `resolve`'s error, and the store error.
pub(super) fn load_or_resolve<F>(
    target_root: &Utf8Path,
    key: &str,
    under_nextest: bool,
    resolve: F,
) -> Result<FixtureGraph>
where
    F: FnOnce() -> Result<FixtureGraph>,
{
    if let Some(graph) = load(target_root, key)? {
        return Ok(graph);
    }
    if under_nextest {
        return Err(cache_miss(target_root));
    }
    let graph = resolve()?;
    store(target_root, key, &graph)?;
    Ok(graph)
}

/// Admit or resolve the graph from the family's resolved inputs.
///
/// # Errors
///
/// As [`load_or_resolve`], [`utf8_root`], and [`resolve_live`]'s errors on the
/// lazy path.
pub(super) fn load_or_refresh(
    inputs: &Inputs,
    budget: Budget,
    under_nextest: bool,
) -> Result<FixtureGraph> {
    let target_root = utf8_root(&inputs.1)?;
    load_or_resolve(&target_root, &record_key(inputs)?, under_nextest, || {
        resolve_live(&inputs.0, budget)
    })
}

/// The key a record must carry to describe `inputs`.
///
/// The family input hash covers the files the graph derives from; the target
/// selection covers the graph's target filtering. `cargo tree` applies the
/// host's target unless `CARGO_BUILD_TARGET` names another, so the same files
/// can resolve different closures under two selections. When that variable
/// names a target-specification file, the file's contents are part of the key
/// too: editing the specification changes the graph without changing its path.
/// The build stamp already records the variable as part of the build
/// environment; the graph key must agree, or a target change could pair a new
/// stamp with an old declaration and leave the new target's packages unowned.
///
/// # Errors
///
/// Returns the read error when a named target specification exists but cannot
/// be read and hashed.
pub(super) fn record_key(inputs: &Inputs) -> Result<String> {
    let target = inputs
        .0
        .get("CARGO_BUILD_TARGET")
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_default();
    let specification = target_specification(&inputs.0)?;
    Ok(match specification {
        Some(specification) => {
            format!("{}|target={target}|specification={specification}", inputs.2)
        }
        None => format!("{}|target={target}", inputs.2),
    })
}

/// Hash the target-specification file named by `CARGO_BUILD_TARGET`, if any.
///
/// Cargo resolves a path-valued target against the command's working
/// directory, which for both graph queries is the fixture directory. A target
/// triple names no file here and contributes nothing; a specification file is
/// hashed by the harness helper, so its contents and provenance both reach the
/// record key.
///
/// # Errors
///
/// Returns the read error when the specification path exists but cannot be
/// read.
fn target_specification(environment: &nested_cargo::NestedCargoEnv) -> Result<Option<String>> {
    let Some(target) = environment.get("CARGO_BUILD_TARGET") else {
        return Ok(None);
    };
    let target = Path::new(target);
    let resolved = if target.is_absolute() {
        target.to_path_buf()
    } else {
        fixture_dir().join(target)
    };
    if !resolved.is_file() {
        return Ok(None);
    }
    nested_cargo::input_hash(&[resolved])
        .map(Some)
        .map_err(Into::into)
}

/// The target root as a UTF-8 path, for the capability-scoped record I/O.
///
/// # Errors
///
/// Returns an error when the root is not valid UTF-8, rather than encoding it
/// lossily and naming a different directory.
fn utf8_root(target_root: &Path) -> Result<Utf8PathBuf> {
    Utf8PathBuf::from_path_buf(target_root.to_path_buf()).map_err(|path| {
        eyre::eyre!(
            concat!(
                "the CLI fixture target root {} is not valid UTF-8, so the graph record ",
                "cannot be named"
            ),
            path.display()
        )
    })
}

/// Read the record from `target_root`, treating absence as no record.
///
/// # Errors
///
/// Returns the read error for a target root or record that exists but cannot
/// be read, and the parse error for a record that is not valid JSON.
fn read_record(target_root: &Utf8Path) -> Result<Option<GraphRecord>> {
    let directory = match Dir::open_ambient_dir(target_root, ambient_authority()) {
        Ok(directory) => directory,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(error)
                .wrap_err_with(|| format!("opening the CLI fixture target root {target_root}"));
        }
    };
    let text = match directory.read_to_string(GRAPH_FILE) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(error).wrap_err_with(|| {
                format!(
                    "reading the cached fixture graph {}",
                    record_path(target_root)
                )
            });
        }
    };
    serde_json::from_str(&text).map(Some).map_err(|error| {
        eyre::eyre!(
            concat!(
                "the cached fixture graph {} is not valid JSON: {}; delete that file, ",
                "then run `make prefetch-fixture-deps`, then `make prepare-nested-fixtures`"
            ),
            record_path(target_root),
            error
        )
    })
}

/// The refusal a timed test produces when nextest finds no current record.
fn cache_miss(target_root: &Utf8Path) -> eyre::Report {
    eyre::eyre!(
        concat!(
            "the cached CLI fixture graph {} was not written for the current inputs, so this ",
            "timed test will not resolve the fixture live. Run `make prefetch-fixture-deps`, ",
            "then `make prepare-nested-fixtures`."
        ),
        record_path(target_root)
    )
}

/// The record's full path, for diagnostics.
fn record_path(target_root: &Utf8Path) -> String { target_root.join(GRAPH_FILE).to_string() }

/// Build the `cargo metadata` command in the fixture build's environment.
///
/// Split out from [`metadata`] so the command's arguments and environment can
/// be asserted without spawning Cargo. The child starts from an empty
/// environment and receives exactly the filtered fixture environment, so a
/// `CARGO_HOME`, registry setting or offline flag the build is given also
/// applies to this query.
fn metadata_command(
    environment: &nested_cargo::NestedCargoEnv,
    fixture: &Path,
) -> std::process::Command {
    let mut command = cargo_metadata::MetadataCommand::new();
    command
        // The same Cargo the fixture build runs: a PATH lookup could select a
        // different toolchain from the one that resolves the build's graph.
        .cargo_path(env!("CARGO"))
        .manifest_path(fixture.join("Cargo.toml"))
        .current_dir(fixture)
        // The fixture commits its lockfile, so resolution needs no registry.
        // `--offline` keeps a registry hiccup from reading as a broken graph.
        .other_options(vec!["--locked".to_owned(), "--offline".to_owned()]);
    let mut cargo = command.cargo_command();
    environment.apply_to(&mut cargo);
    cargo
}

/// Resolve the fixture's metadata with one bounded Cargo query.
///
/// Returns the JSON object Cargo printed, with any leading diagnostic lines
/// skipped. Parsing is left to the reader, so the record carries exactly the
/// evidence Cargo produced.
///
/// # Errors
///
/// Returns the spawn or timeout error from the bounded runner, the failure
/// output when Cargo exits non-zero, and an error when no JSON object was
/// printed.
fn metadata(environment: &nested_cargo::NestedCargoEnv, timeout: Duration) -> Result<String> {
    let fixture = fixture_dir();
    let mut command = metadata_command(environment, &fixture);
    let output = nested_cargo::run_bounded_with_timeout(&mut command, timeout)
        .wrap_err_with(|| format!("resolving the fixture metadata in {}", fixture.display()))?;
    if !output.status.success() {
        return Err(eyre::eyre!(
            "`cargo metadata` failed for the CLI fixture:\nstdout:\n{}\nstderr:\n{}\n{COLD_CACHE_REMEDY}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let json = stdout
        .lines()
        .find(|line| line.starts_with('{'))
        .ok_or_else(|| {
            eyre::eyre!("`cargo metadata` for the CLI fixture printed no JSON object")
        })?;
    Ok(json.to_owned())
}

// The cases live beside this file so the module keeps its share of the
// repository's line budget.
#[cfg(test)]
#[path = "tests/graph_cache.rs"]
mod tests;
