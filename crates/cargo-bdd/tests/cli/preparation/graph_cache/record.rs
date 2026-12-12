//! The cached graph's admission key.
//!
//! The record is a small JSON file under the target root. Its key identifies
//! the exact fixture graph the queries would resolve: the family input hash,
//! the target selection, the host identity, a digest of the filtered build
//! environment, the resolved Cargo and compiler identities, and the contents
//! of every target specification the configuration names. The file's grammar
//! and I/O live in the `io` submodule; the toolchain probe in `identity`, the
//! configuration specification hashing in `targets`, and this module composes
//! and validates the key.

use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash as _, Hasher as _},
    path::Path,
};

use eyre::Result;
use rstest_bdd_harness::nested_cargo;

use super::super::{budget::Inputs, fixture_dir};

#[path = "record/identity.rs"]
mod identity;
#[path = "record/io.rs"]
mod io;
#[path = "record/targets.rs"]
mod targets;

pub(in crate::preparation) use identity::{target_selection, toolchain_identity};
pub(in crate::preparation) use io::{GRAPH_FILE, cache_miss, load, store};
pub(in crate::preparation) use targets::{configuration_specifications, specification_hashes};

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
/// old declaration and leave the new target's packages unowned. A digest of
/// the build-relevant environment, the resolved Cargo and compiler identity,
/// and the contents of every target-specification file named by Cargo
/// configuration are part of the key for the same reason: each can change the
/// resolved closure without changing a fixture file.
///
/// # Errors
///
/// Returns the read, parse or hash error for a named target specification or a
/// discovered Cargo configuration, and the probe error when the toolchain
/// cannot be identified.
pub(in crate::preparation) fn record_key(inputs: &Inputs) -> Result<String> {
    let target = targets::effective_target(&inputs.0)?
        .map_or_else(String::new, |configured| configured.describe());
    let host = format!(
        "{}/{}/{HOST_ENV}",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    let specification = target_specification(&inputs.0)?;
    let environment = environment_digest(&inputs.0);
    let toolchain = identity::toolchain_identity(&inputs.0)?;
    let configuration =
        targets::configuration_specifications(&crate::workspace_root(), &fixture_dir())?;
    let specifications = specification.map_or_else(
        || format!("config:{configuration}"),
        |specification| format!("env:{specification};config:{configuration}"),
    );
    Ok(compose_key(KeyParts {
        inputs: &inputs.2,
        target: &target,
        host: &host,
        environment: &environment,
        toolchain: &toolchain,
        specifications: &specifications,
    }))
}

/// The parts an admission key is composed from.
///
/// A struct rather than six positional arguments: the parts belong together,
/// and a positional call would make a target/host/environment swap compile.
/// Every field is a shared string, so the struct is cheap to copy.
#[derive(Clone, Copy)]
pub(in crate::preparation) struct KeyParts<'a> {
    /// The family input hash.
    pub(in crate::preparation) inputs: &'a str,
    /// The target selection, or the empty string when none is named.
    pub(in crate::preparation) target: &'a str,
    /// The host identity the queries default to.
    pub(in crate::preparation) host: &'a str,
    /// The build-relevant environment's digest.
    pub(in crate::preparation) environment: &'a str,
    /// The resolved Cargo and compiler identity.
    pub(in crate::preparation) toolchain: &'a str,
    /// The hashes of every named target specification.
    pub(in crate::preparation) specifications: &'a str,
}

/// Compose the admission key from its parts, escaping each one.
///
/// The escaping is what makes the composition injective: without it, a target
/// of `a|host=y` with host `z` would compose the same key as a target of `a`
/// with host `y|host=z`. A key collision would let one selection's graph be
/// admitted for another, which is the stale-declaration defect the key exists
/// to prevent.
pub(in crate::preparation) fn compose_key(parts: KeyParts<'_>) -> String {
    format!(
        "{}|target={}|host={}|environment={}|toolchain={}|specifications={}",
        escape_key_component(parts.inputs),
        escape_key_component(parts.target),
        escape_key_component(parts.host),
        escape_key_component(parts.environment),
        escape_key_component(parts.toolchain),
        escape_key_component(parts.specifications)
    )
}

/// Environment variables that can change the graph the queries resolve.
///
/// This is the build-relevant set the preparation stamp also fingerprints.
/// Everything else (`NEXTEST_*`, logging filters, thread counts) is excluded:
/// two nextest invocations — the preparation pass and the timed pass — carry
/// different run identifiers, and hashing those would make every prepared
/// record a miss.
const BUILD_ENV_EXACT: [&str; 5] = [
    "RUSTFLAGS",
    "CARGO_ENCODED_RUSTFLAGS",
    "CARGO_INCREMENTAL",
    "RUSTDOCFLAGS",
    "RUSTUP_TOOLCHAIN",
];

/// Prefixes whose whole variable set can change the resolved graph.
const BUILD_ENV_PREFIXES: [&str; 5] = [
    "RUSTC",
    "RUSTDOC",
    "CARGO_BUILD_",
    "CARGO_PROFILE_",
    "CARGO_TARGET_",
];

/// Digest the build-relevant part of the environment the queries run with.
///
/// A different compiler or a flag that changes the resolved target's cfg set
/// can change the closure without changing a fixture file. The build stamp
/// records the same variables; including their digest here keeps a new stamp
/// from being paired with an old declaration.
pub(in crate::preparation) fn environment_digest(
    environment: &nested_cargo::NestedCargoEnv,
) -> String {
    let mut hasher = DefaultHasher::new();
    for (key, value) in environment.iter() {
        let name = key.to_string_lossy();
        let relevant = BUILD_ENV_EXACT.contains(&name.as_ref())
            || BUILD_ENV_PREFIXES
                .iter()
                .any(|prefix| name.starts_with(prefix));
        if relevant {
            key.hash(&mut hasher);
            value.hash(&mut hasher);
        }
    }
    format!("{:016x}", hasher.finish())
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
    let target = target.to_string_lossy();
    let target = target.trim();
    if !targets::is_specification(target) {
        return Ok(None);
    }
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
