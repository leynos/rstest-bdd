//! Reading and writing the cached graph record.
//!
//! The record is a small JSON file under the target root. Reading is
//! deliberately strict: a current key and format admit it, anything else is a
//! miss, and a file that cannot be parsed is an error with a recovery, because
//! silently discarding the evidence would be worse than refusing. Writes go
//! through a temporary sibling so a killed preparation never leaves a
//! half-written record.

use std::{
    io,
    sync::atomic::{AtomicU64, Ordering},
};

use camino::Utf8Path;
use cap_std::{ambient_authority, fs_utf8::Dir};
use eyre::{Context, Result};
use serde::{Deserialize, Serialize};

use super::super::{FixtureGraph, TargetSpec};

/// The file the record is stored in, below the target root.
///
/// The `rstest-bdd-` infix keeps it apart from Cargo's own entries without
/// colliding with the build stamp's `.rstest-bdd-prepared` suffix.
pub(in crate::preparation) const GRAPH_FILE: &str = ".cargo-bdd-cli.rstest-bdd-graph.json";

/// The record's own format version.
///
/// A record written in an older shape is a miss rather than a parse failure:
/// the next preparation rewrites it.
const FORMAT_VERSION: u32 = 4;

/// Distinguishes temporary files written by threads of one process.
///
/// Plain `cargo test` runs the cases of a binary on several threads, and two
/// of them can miss and resolve the graph at once. A temporary name carrying
/// only the process id would then have them truncate each other's file and
/// race the rename; the counter gives each write its own sibling.
static TEMPORARY_WRITES: AtomicU64 = AtomicU64::new(0);

/// The version field, readable without the rest of a record's shape.
#[derive(Debug, Deserialize)]
struct RecordHeader {
    /// The record shape this file claims.
    format: u32,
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
    /// The targets the tree query resolved, in Cargo's deduplicated order.
    targets: Vec<TargetSpec>,
    /// The host triple build dependencies and proc macros compile for.
    host: String,
    /// The `rustc --print cfg` lines for the host.
    host_cfg: Vec<String>,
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
pub(in crate::preparation) fn load(
    target_root: &Utf8Path,
    key: &str,
) -> Result<Option<FixtureGraph>> {
    let Some(record) = read_record(target_root)? else {
        return Ok(None);
    };
    if record.format != FORMAT_VERSION || record.inputs != key {
        return Ok(None);
    }
    let graph = FixtureGraph {
        closure: record.closure,
        metadata_json: record.metadata_json,
        targets: record.targets,
        host: record.host,
        host_cfg: record.host_cfg,
    };
    graph.validate().wrap_err_with(|| {
        format!(
            concat!(
                "the cached fixture graph {} is incomplete: delete that file, then run ",
                "`make prefetch-fixture-deps`, then `make prepare-nested-fixtures`"
            ),
            record_path(target_root)
        )
    })?;
    Ok(Some(graph))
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
pub(in crate::preparation) fn store(
    target_root: &Utf8Path,
    key: &str,
    graph: &FixtureGraph,
) -> Result<()> {
    graph
        .validate()
        .wrap_err("the fixture graph must carry complete evidence")?;
    let record = GraphRecord {
        format: FORMAT_VERSION,
        inputs: key.to_owned(),
        closure: graph.closure.clone(),
        metadata_json: graph.metadata_json.clone(),
        targets: graph.targets.clone(),
        host: graph.host.clone(),
        host_cfg: graph.host_cfg.clone(),
    };
    let json = serde_json::to_vec(&record).wrap_err("the fixture graph record must serialize")?;
    Dir::create_ambient_dir_all(target_root, ambient_authority())
        .wrap_err_with(|| format!("creating the CLI fixture target root {target_root}"))?;
    let directory = Dir::open_ambient_dir(target_root, ambient_authority())
        .wrap_err_with(|| format!("opening the CLI fixture target root {target_root}"))?;
    let write = TEMPORARY_WRITES.fetch_add(1, Ordering::Relaxed);
    let temporary = format!("{GRAPH_FILE}.{}.{write}.tmp", std::process::id());
    if let Err(error) = directory.write(&temporary, &json) {
        let _ = directory.remove_file(&temporary);
        return Err(error).wrap_err_with(|| format!("writing the fixture graph in {target_root}"));
    }
    if let Err(error) = directory.rename(&temporary, &directory, GRAPH_FILE) {
        // A failed rename must not leave the full temporary record behind;
        // the published record is only replaced by the rename itself.
        let _ = directory.remove_file(&temporary);
        return Err(error)
            .wrap_err_with(|| format!("installing the fixture graph in {target_root}"));
    }
    Ok(())
}

/// The refusal a timed test produces when nextest finds no current record.
pub(in crate::preparation) fn cache_miss(target_root: &Utf8Path) -> eyre::Report {
    eyre::eyre!(
        concat!(
            "the cached CLI fixture graph {} was not written for the current inputs, so this ",
            "timed test will not resolve the fixture live. Run `make prefetch-fixture-deps`, ",
            "then `make prepare-nested-fixtures`."
        ),
        record_path(target_root)
    )
}

/// Read the record from `target_root`, treating absence as no record.
///
/// # Errors
///
/// Returns the read error for a target root or record that exists but cannot
/// be read, and the parse error for a record that is not valid JSON.
fn read_record(target_root: &Utf8Path) -> Result<Option<GraphRecord>> {
    let Some(directory) = open_root(target_root)? else {
        return Ok(None);
    };
    let Some(text) = read_text(&directory, target_root)? else {
        return Ok(None);
    };
    // Read the version before the body. A record written in an older shape
    // may no longer deserialize as the current struct, and that must be a
    // miss, not the corrupt-file error that tells the reader to delete it.
    let header: RecordHeader =
        serde_json::from_str(&text).map_err(|error| invalid_record(target_root, error))?;
    if header.format != FORMAT_VERSION {
        return Ok(None);
    }
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|error| invalid_record(target_root, error))
}

/// The refusal for a cached record that cannot be parsed as its version says.
fn invalid_record(target_root: &Utf8Path, error: impl std::fmt::Display) -> eyre::Report {
    eyre::eyre!(
        concat!(
            "the cached fixture graph {} is not valid JSON: {}; delete that file, ",
            "then run `make prefetch-fixture-deps`, then `make prepare-nested-fixtures`"
        ),
        record_path(target_root),
        error
    )
}

/// Open the target root, reporting only its absence as `None`.
///
/// # Errors
///
/// Returns the open error for a root that exists but cannot be opened.
fn open_root(target_root: &Utf8Path) -> Result<Option<Dir>> {
    match Dir::open_ambient_dir(target_root, ambient_authority()) {
        Ok(directory) => Ok(Some(directory)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error)
            .wrap_err_with(|| format!("opening the CLI fixture target root {target_root}")),
    }
}

/// Read the record file, reporting only its absence as `None`.
///
/// # Errors
///
/// Returns the read error for a record that exists but cannot be read.
fn read_text(directory: &Dir, target_root: &Utf8Path) -> Result<Option<String>> {
    match directory.read_to_string(GRAPH_FILE) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).wrap_err_with(|| {
            format!(
                "reading the cached fixture graph {}",
                record_path(target_root)
            )
        }),
    }
}

/// The record's full path, for diagnostics.
fn record_path(target_root: &Utf8Path) -> String { target_root.join(GRAPH_FILE).to_string() }
