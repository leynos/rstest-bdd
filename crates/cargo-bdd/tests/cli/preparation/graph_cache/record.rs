//! The cached graph's on-disk record and admission key.
//!
//! A record is a small JSON file under the target root. It carries the
//! admission key it was written for, the fixture's tree closure and the raw
//! `cargo metadata` output. Reading is deliberately strict: a matching key and
//! format admit the record, anything else is a miss, and a file that cannot be
//! parsed is an error with a recovery, because silently discarding the
//! evidence would be worse than refusing.

use std::{
    io,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

use camino::Utf8Path;
use cap_std::{ambient_authority, fs_utf8::Dir};
use eyre::{Context, Result};
use rstest_bdd_harness::nested_cargo;
use serde::{Deserialize, Serialize};

use super::{
    super::{budget::Inputs, fixture_dir},
    FixtureGraph,
};

/// The file the record is stored in, below the target root.
///
/// The `rstest-bdd-` infix keeps it apart from Cargo's own entries without
/// colliding with the build stamp's `.rstest-bdd-prepared` suffix.
pub(super) const GRAPH_FILE: &str = ".cargo-bdd-cli.rstest-bdd-graph.json";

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

/// The compiler target environment the test binary was built for.
///
/// The operating system and architecture do not distinguish `windows-gnu`
/// from `windows-msvc`, and a target-gated fixture dependency can resolve
/// differently between them. Cargo does not give crate code the full triple,
/// but `target_env` names the ABI that changes such a dependency's presence.
pub(super) const HOST_ENV: &str = if cfg!(target_env = "msvc") {
    "msvc"
} else if cfg!(target_env = "gnu") {
    "gnu"
} else if cfg!(target_env = "musl") {
    "musl"
} else {
    "none"
};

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
pub(in crate::preparation) fn store(
    target_root: &Utf8Path,
    key: &str,
    graph: &FixtureGraph,
) -> Result<()> {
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

/// The key a record must carry to describe `inputs`.
///
/// The family input hash covers the files the graph derives from; the target
/// selection covers the graph's target filtering. `cargo tree` applies the
/// host's target unless `CARGO_BUILD_TARGET` names another, so the same files
/// can resolve different closures under two selections. When no target is
/// named, the host the test binary was built for is part of the key, because a
/// target root reused under another host architecture or ABI must not admit a
/// graph resolved for the first. When that variable names a
/// target-specification file, the file's contents are part of the key too:
/// editing the specification changes the graph without changing its path. The
/// build stamp already records the variable as part of the build environment;
/// the graph key must agree, or a target change could pair a new stamp with an
/// old declaration and leave the new target's packages unowned. A
/// target-specification file referenced by a configuration's `build.target`
/// is outside this computation; the configuration that names it is hashed, so
/// changing the selection there is caught, but editing the referenced file in
/// place is not.
///
/// # Errors
///
/// Returns the read error when a named target specification exists but cannot
/// be read and hashed.
pub(in crate::preparation) fn record_key(inputs: &Inputs) -> Result<String> {
    let target = inputs
        .0
        .get("CARGO_BUILD_TARGET")
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_default();
    let host = format!(
        "{}/{}/{HOST_ENV}",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    let specification = target_specification(&inputs.0)?;
    Ok(compose_key(
        &inputs.2,
        &target,
        &host,
        specification.as_deref(),
    ))
}

/// Compose the admission key from its parts, escaping each one.
///
/// The escaping is what makes the composition injective: without it, a target
/// of `a|host=b` with host `z` would compose the same key as a target of `a`
/// with host `y|host=z`. A key collision would let one selection's graph be
/// admitted for another, which is the stale-declaration defect the key exists
/// to prevent.
pub(in crate::preparation) fn compose_key(
    inputs: &str,
    target: &str,
    host: &str,
    specification: Option<&str>,
) -> String {
    let mut key = format!(
        "{}|target={}|host={}",
        escape_key_component(inputs),
        escape_key_component(target),
        escape_key_component(host)
    );
    if let Some(specification) = specification {
        key.push_str("|specification=");
        key.push_str(&escape_key_component(specification));
    }
    key
}

/// Escape a key component so a separator inside it cannot forge a boundary.
fn escape_key_component(value: &str) -> String { value.replace('\\', "\\\\").replace('|', "\\|") }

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

/// Refuse to publish a graph whose key no longer describes `inputs`.
///
/// The graph queries run after the caller hashed the inputs. If an edit lands
/// in between, the resolved graph describes the new inputs while the key names
/// the old ones; publishing it would let the old key later admit the new
/// graph. Rehashing the family roots after resolution and recomputing the rest
/// of the key closes that window: a mismatch is refused and the next
/// preparation starts again from a fresh hash.
///
/// # Errors
///
/// Returns the recomputation error, or the mismatch error naming the remedy.
pub(in crate::preparation) fn ensure_key_stable(expected: &str, inputs: &Inputs) -> Result<()> {
    ensure_key_stable_with(expected, inputs, super::super::family_inputs)
}

/// [`ensure_key_stable`] with the source digest supplied.
///
/// `source_digest` must hash the same roots the family hashed for `inputs.2`.
/// Production passes the family's own hasher; a regression supplies a changed
/// digest, because editing a real manifest is not something a test may do to
/// the checkout it is running from.
///
/// # Errors
///
/// Returns the source digest's error, or the refusal when either the digest or
/// the rest of the key no longer matches.
pub(in crate::preparation) fn ensure_key_stable_with<F>(
    expected: &str,
    inputs: &Inputs,
    source_digest: F,
) -> Result<()>
where
    F: FnOnce() -> Result<String>,
{
    if source_digest()? != inputs.2 || record_key(inputs)? != expected {
        return Err(key_changed());
    }
    Ok(())
}

/// The refusal produced when the inputs changed during resolution.
fn key_changed() -> eyre::Report {
    eyre::eyre!(concat!(
        "the CLI fixture inputs changed while their graph was being resolved, so the ",
        "resolved graph was not cached. Re-run `make prepare-nested-fixtures`."
    ))
}

/// The refusal a timed test produces when nextest finds no current record.
pub(super) fn cache_miss(target_root: &Utf8Path) -> eyre::Report {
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
