//! Registry collection driven by the harness process supervisor.
//!
//! Every child `cargo-bdd` spawns — `cargo metadata`, each `cargo test --no-run`
//! build, and each test binary — is run through
//! [`nested_cargo::run_bounded_capture`], which owns process lifetime, bounded
//! pipe draining, and process-tree termination. This module adapts that
//! supervisor's [`ProcessCapture`] to the registry protocol:
//!
//! * **Metadata.** The complete stdout is required before parsing; the first line beginning with
//!   `{` is bounded by the per-record limit and handed to
//!   [`cargo_metadata::MetadataCommand::parse`], keeping Cargo's own parser.
//! * **Builds.** The filtered environment (`build_child_env`, coverage sent to a child scratch
//!   file) and the command line are unchanged. A successful exit with complete stdout decodes the
//!   newline-delimited Cargo messages into test executable paths; an ordinary failed build
//!   (non-zero exit with complete streams) warns and is skipped. See [`build`].
//! * **Dumps.** A test binary's complete stdout is preflighted, decoded, and admitted against
//!   cumulative byte and entry budgets before it changes the accepted registry. Unsupported dump
//!   flags (non-zero exit, complete stderr) warn and are skipped; every other failure aborts
//!   collection.
//!
//! The two warning-and-skip cases are successful omissions; everything else
//! leaves report stdout empty because `cli::write_listing` publishes nothing
//! until [`super::collect_registry`] returns.

use std::{path::Path, process::Command, time::Duration};

use eyre::{Context, Result, bail, eyre};
use rstest_bdd_harness::nested_cargo::{
    self,
    ChildOutcome,
    CollectionTerminal,
    NestedCargoEnv,
    ProcessCapture,
};
use tracing::warn;

use super::{
    RegistryDump,
    admission::{Admission, AdmissionLimits, AdmissionRefusal, DumpCost},
    decode::decode_registry_dump,
    dump,
    is_unrecognized_dump_steps,
    limits::RegistryLimits,
};

#[cfg(test)]
mod admit_tests;
#[cfg(test)]
mod aggregate_tests;
#[cfg(all(test, unix))]
mod boundary;
#[cfg(all(test, unix))]
mod boundary_tests;
mod build;
#[cfg(all(test, unix))]
mod metadata_boundary_tests;
mod stream;

use build::{BuildContext, build_test_binaries, has_test_targets};
use stream::{complete_or_incomplete, run_supervised};

/// The Cargo invocations registry collection needs, injectable for tests.
///
/// Production supplies [`ProductionCargo`], whose commands are the exact ones
/// the previous direct-spawn implementation built: `MetadataCommand`'s own
/// command line for metadata and the harness's filtered `cargo_command` for
/// builds. Boundary tests supply a fake that returns a scripted local program,
/// so the whole collection loop can be driven without a real Cargo.
pub(super) trait CargoCommands {
    /// The `cargo metadata` command with Cargo's own argument list.
    fn metadata_command(&self) -> Command;
    /// The nested `cargo` command for a filtered child environment.
    fn build_command(&self, env: &NestedCargoEnv, cwd: &Path) -> Command;
}

/// Production Cargo commands.
pub(super) struct ProductionCargo;

impl CargoCommands for ProductionCargo {
    fn metadata_command(&self) -> Command { cargo_metadata::MetadataCommand::new().cargo_command() }

    fn build_command(&self, env: &NestedCargoEnv, cwd: &Path) -> Command {
        nested_cargo::cargo_command(env, cwd)
    }
}

/// Collect a registry using the production limits and the harness's default
/// invocation deadline.
///
/// # Errors
///
/// Returns an error when metadata, a build message, a dump, or admission fails
/// in a way the skip policy does not allow. A returned error means the listing
/// must not be published.
pub(crate) fn collect_registry() -> Result<RegistryDump> {
    collect_registry_with(RegistryLimits::DEFAULT, super::INVOCATION_TIMEOUT)
}

/// Collect a registry with explicit limits and timeout, for boundary tests.
///
/// `timeout` bounds every supervised invocation; `limits.stream_bytes` caps
/// each captured stream, `limits.record_bytes` caps one decoded record, and
/// `limits.registry_bytes` / `limits.registry_entries` bound the aggregate
/// admitted dumps.
pub(crate) fn collect_registry_with(
    limits: RegistryLimits,
    timeout: Duration,
) -> Result<RegistryDump> {
    collect_registry_using(&ProductionCargo, limits, timeout)
}

/// Collect a registry through an injected Cargo command source.
///
/// This is the same loop as [`collect_registry`]; the seam exists so boundary
/// tests can drive metadata, builds, and dumps with local fake programs.
pub(super) fn collect_registry_using(
    cargo: &dyn CargoCommands,
    limits: RegistryLimits,
    timeout: Duration,
) -> Result<RegistryDump> {
    let metadata = load_metadata(cargo, limits, timeout)?;
    if !has_test_targets(&metadata) {
        return Ok(RegistryDump::default());
    }
    let context = BuildContext {
        cargo,
        metadata: &metadata,
        limits,
        timeout,
    };
    let bins = build_test_binaries(&context)?;
    let mut collected = Collector::new(limits);
    for bin in bins {
        collected.collect_binary(&bin, timeout)?;
    }
    Ok(collected.into_registry())
}

/// Run `cargo metadata` under the supervisor and parse its complete output.
///
/// The command is built by [`cargo_metadata::MetadataCommand`] itself, so the
/// argument list, environment and working-directory semantics stay exactly
/// those of the previous direct `exec()` call; only the capture route changes.
fn load_metadata(
    cargo: &dyn CargoCommands,
    limits: RegistryLimits,
    timeout: Duration,
) -> Result<cargo_metadata::Metadata> {
    let mut cmd = cargo.metadata_command();
    let capture = run_supervised(&mut cmd, limits, timeout, "metadata")
        .context("running `cargo metadata`")?;
    // Match the previous `MetadataCommand::exec` rule: a non-zero exit fails
    // the lookup even if the partial stdout happens to contain a JSON object.
    let status = stream::exited(capture.child(), "`cargo metadata`")?;
    if !status.success() {
        let stderr = String::from_utf8_lossy(capture.stderr().bytes());
        bail!("`cargo metadata` failed ({status}): {stderr}");
    }
    let stdout = complete_or_incomplete(
        &capture,
        capture.stdout(),
        "`cargo metadata`",
        limits.stream_bytes,
    )?;
    // Metadata is one JSON document spanning the whole stream, so the stream
    // bound is the bound on the selected line; the per-record limit covers
    // individual build-message lines and dump entries.
    parse_metadata(stdout, limits.stream_bytes)
}

/// Parse complete `cargo metadata` stdout, bounding the selected JSON line.
fn parse_metadata(stdout: &[u8], line_limit: usize) -> Result<cargo_metadata::Metadata> {
    let text = std::str::from_utf8(stdout)
        .wrap_err("`cargo metadata` emitted stdout that is not valid UTF-8")?;
    let Some(line) = text.lines().find(|line| line.starts_with('{')) else {
        bail!("`cargo metadata` printed no JSON object");
    };
    if line.len() > line_limit {
        bail!(
            "`cargo metadata` JSON object is {} bytes, above the {line_limit}-byte stream limit",
            line.len()
        );
    }
    cargo_metadata::MetadataCommand::parse(line).wrap_err("failed to parse `cargo metadata` JSON")
}

/// Accumulates admitted dumps while enforcing cumulative bounds.
struct Collector {
    /// The registry built from the dumps admitted so far.
    registry: RegistryDump,
    /// Running wire-byte and entry totals of the admitted dumps.
    admission: Admission,
    /// The bounds every dump and the running totals are checked against.
    limits: RegistryLimits,
}

impl Collector {
    /// Start from an empty registry and zero totals.
    fn new(limits: RegistryLimits) -> Self {
        Self {
            registry: RegistryDump::default(),
            admission: Admission::default(),
            limits,
        }
    }

    /// Take the admitted registry.
    fn into_registry(self) -> RegistryDump { self.registry }

    /// Run one test binary and, if it yields a dump, admit it atomically.
    fn collect_binary(&mut self, bin: &Path, timeout: Duration) -> Result<()> {
        let mut cmd = Command::new(bin);
        cmd.arg("--dump-steps").env("RSTEST_BDD_DUMP_STEPS", "1");
        let capture = run_supervised(&mut cmd, self.limits, timeout, "dump")
            .with_context(|| format!("failed to run test binary {}", bin.display()))?;
        let Some(stdout) = classify_binary(bin, &capture, self.limits)? else {
            return Ok(());
        };
        self.admit(bin, stdout)
    }

    /// Preflight, decode, and admit one binary's complete stdout.
    fn admit(&mut self, bin: &Path, stdout: &[u8]) -> Result<()> {
        let limits = admission_limits(self.limits);
        let counts = dump::preflight(stdout, self.limits.record_bytes)
            .with_context(|| format!("invalid registry dump from {}", bin.display()))?;
        let wire = DumpCost {
            bytes: stdout.len(),
            ..counts
        };
        // Refuse obviously oversized dumps before the owned decode allocates
        // strings for their entries.
        self.admission
            .admit(wire, limits)
            .map_err(|refusal| refusal_error(bin, refusal))?;
        let dump = decode_registry_dump(stdout)
            .with_context(|| format!("invalid registry dump from {}", bin.display()))?;
        // Re-check with the real decoded lengths: the wire charge is the same
        // and the entry counts must agree with what was decoded.
        let decoded = DumpCost {
            bytes: stdout.len(),
            steps: dump.steps.len(),
            scenarios: dump.scenarios.len(),
            bypassed_steps: dump.bypassed_steps.len(),
        };
        self.admission = self
            .admission
            .admit(decoded, limits)
            .map_err(|refusal| refusal_error(bin, refusal))?;
        self.registry.merge(dump);
        Ok(())
    }
}

/// Project the registry bounds onto the admission limits.
fn admission_limits(limits: RegistryLimits) -> AdmissionLimits {
    AdmissionLimits {
        bytes: limits.registry_bytes,
        steps: limits.registry_entries,
        scenarios: limits.registry_entries,
        bypassed_steps: limits.registry_entries,
    }
}

/// Classify a test binary's supervised capture, returning its complete stdout
/// when the binary supports the dump flag, or `None` on a supported skip.
fn classify_binary<'a>(
    bin: &Path,
    capture: &'a ProcessCapture,
    limits: RegistryLimits,
) -> Result<Option<&'a [u8]>> {
    let subject = format!("test binary {}", bin.display());
    match capture.child() {
        ChildOutcome::Exited(status) if status.success() => {
            let stdout =
                complete_or_incomplete(capture, capture.stdout(), &subject, limits.stream_bytes)?;
            Ok(Some(stdout))
        }
        ChildOutcome::Exited(_) => handle_binary_failure(bin, capture),
        ChildOutcome::TimedOut => bail!("{subject} timed out before finishing"),
        ChildOutcome::WaitFailed(error) => bail!("waiting for {subject} failed: {error}"),
    }
}

/// Handle a non-zero binary exit: unsupported flags skip, anything else fails.
fn handle_binary_failure<'a>(bin: &Path, capture: &ProcessCapture) -> Result<Option<&'a [u8]>> {
    if !matches!(capture.stderr().terminal(), CollectionTerminal::Eof)
        || capture.stderr().discarded_excess()
    {
        bail!(
            "test binary {} failed with incomplete stderr: {}",
            bin.display(),
            capture.stderr().terminal_description()
        );
    }
    let stderr = String::from_utf8_lossy(capture.stderr().bytes());
    if is_unrecognized_dump_steps(&stderr) {
        warn!(
            binary = %bin.file_name().unwrap_or_default().to_string_lossy(),
            reason = "unsupported-dump-steps",
            "registry collection skipped the binary"
        );
        return Ok(None);
    }
    bail!("test binary {} failed: {stderr}", bin.display());
}

/// Describe an admission refusal with the binary it came from.
fn refusal_error(bin: &Path, refusal: AdmissionRefusal) -> eyre::Report {
    let category = refusal.category.label();
    refusal.proposed.map_or_else(
        || eyre!("registry {category} total from {} overflows", bin.display()),
        |total| {
            eyre!(
                "registry dump from {} exceeds its {category} budget: {total} > {}",
                bin.display(),
                refusal.limit
            )
        },
    )
}
