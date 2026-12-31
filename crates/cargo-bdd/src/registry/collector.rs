//! Registry collection driven by the harness process supervisor.
//!
//! Every child `cargo-bdd` spawns — `cargo metadata`, each `cargo test --no-run`
//! build, and each test binary — is run through
//! [`nested_cargo::run_bounded_capture`], which owns process lifetime, bounded
//! pipe draining, and process-tree termination. This module adapts that
//! supervisor's [`ProcessCapture`] to the registry protocol:
//!
//! * **Metadata.** The complete stdout is required before parsing; the first
//!   line beginning with `{` is bounded by the per-record limit and handed to
//!   [`cargo_metadata::MetadataCommand::parse`], keeping Cargo's own parser.
//! * **Builds.** The filtered environment (`build_child_env`, coverage sent to
//!   a child scratch file) and the command line are unchanged. A successful
//!   exit with complete stdout decodes the newline-delimited Cargo messages into
//!   test executable paths; an ordinary failed build (non-zero exit with
//!   complete streams) warns and is skipped.
//! * **Dumps.** A test binary's complete stdout is preflighted, decoded, and
//!   admitted against cumulative byte and entry budgets before it changes the
//!   accepted registry. Unsupported dump flags (non-zero exit, complete stderr)
//!   warn and are skipped; every other failure aborts collection.
//!
//! The two warning-and-skip cases are successful omissions; everything else
//! leaves report stdout empty because `cli::write_listing` publishes nothing
//! until [`super::collect_registry`] returns.

use std::{
    collections::HashSet,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, ExitStatus},
    time::Duration,
};

use cargo_metadata::{Package, PackageId, Target, TargetKind};
use eyre::{Context, Result, bail, eyre};
use rstest_bdd_harness::nested_cargo::{
    self,
    ChildOutcome,
    CollectionTerminal,
    ProcessCapture,
    StreamCapture,
};
use tracing::warn;

use super::admission::{Admission, AdmissionLimits, AdmissionRefusal, DumpCost};
use super::decode::{decode_registry_dump, decode_test_binaries, require_complete};
use super::dump;
use super::limits::RegistryLimits;
use super::{RegistryDump, is_unrecognized_dump_steps};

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
    let metadata = load_metadata(limits, timeout)?;
    if !has_test_targets(&metadata) {
        return Ok(RegistryDump::default());
    }
    let bins = build_test_binaries(&metadata, limits, timeout)?;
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
fn load_metadata(limits: RegistryLimits, timeout: Duration) -> Result<cargo_metadata::Metadata> {
    let mut cmd = cargo_metadata::MetadataCommand::new().cargo_command();
    let capture = run_supervised(&mut cmd, limits, timeout).context("running `cargo metadata`")?;
    let stdout = complete_or_incomplete(&capture, capture.stdout(), "`cargo metadata`", limits.stream_bytes)?;
    parse_metadata(stdout, limits.record_bytes)
}

/// Parse complete `cargo metadata` stdout, bounding the selected JSON line.
fn parse_metadata(stdout: &[u8], record_limit: usize) -> Result<cargo_metadata::Metadata> {
    let text = std::str::from_utf8(stdout)
        .wrap_err("`cargo metadata` emitted stdout that is not valid UTF-8")?;
    let Some(line) = text.lines().find(|line| line.starts_with('{')) else {
        bail!("`cargo metadata` printed no JSON object");
    };
    if line.len() > record_limit {
        bail!(
            "`cargo metadata` JSON object is {} bytes, above the {record_limit}-byte record limit",
            line.len()
        );
    }
    cargo_metadata::MetadataCommand::parse(line)
        .wrap_err("failed to parse `cargo metadata` JSON")
}

/// Run one command under the supervised bounded capture.
fn run_supervised(
    cmd: &mut Command,
    limits: RegistryLimits,
    timeout: Duration,
) -> Result<ProcessCapture> {
    nested_cargo::run_bounded_capture(cmd, timeout, limits.stream_bytes)
        .map_err(|error| eyre!("{error}"))
}

/// Return a stream's complete bytes through the shared decode gate, or an
/// incomplete-stream error naming the child outcome and the stream's terminal
/// reason (including the stream limit when the cap was exceeded).
fn complete_or_incomplete<'a>(
    capture: &ProcessCapture,
    stream: &'a StreamCapture,
    subject: &str,
    limit: usize,
) -> Result<&'a [u8]> {
    match require_complete(stream, limit) {
        Ok(bytes) => Ok(bytes),
        Err(reason) => Err(eyre!(
            "{subject} {}; stream was incomplete: {} ({reason})",
            describe_child(capture.child()),
            stream.terminal_description(),
        )),
    }
}

/// Describe the child outcome for diagnostics.
fn describe_child(outcome: &ChildOutcome) -> String {
    match outcome {
        ChildOutcome::Exited(status) => format!("exited with {status}"),
        ChildOutcome::TimedOut => "timed out".to_owned(),
        ChildOutcome::WaitFailed(error) => format!("wait failed: {error}"),
    }
}

/// Return whether workspace metadata contains at least one test target.
fn has_test_targets(metadata: &cargo_metadata::Metadata) -> bool {
    metadata.packages.iter().any(|p| {
        p.targets
            .iter()
            .any(|target| target.kind.iter().any(|kind| kind == &TargetKind::Test))
    })
}

/// Build workspace test targets and return their executable paths.
fn build_test_binaries(
    metadata: &cargo_metadata::Metadata,
    limits: RegistryLimits,
    timeout: Duration,
) -> Result<Vec<PathBuf>> {
    let workspace: HashSet<_> = metadata.workspace_members.iter().collect();
    let mut bins = Vec::new();
    let mut seen = HashSet::new();
    for package in workspace_packages(&metadata.packages, &workspace) {
        collect_package_binaries(metadata, package, &mut bins, &mut seen, limits, timeout)?;
    }
    bins.sort_by(|a, b| a.as_os_str().cmp(b.as_os_str()));
    Ok(bins)
}

/// Build all test binaries for one workspace package.
fn collect_package_binaries(
    metadata: &cargo_metadata::Metadata,
    package: &Package,
    bins: &mut Vec<PathBuf>,
    seen: &mut HashSet<PathBuf>,
    limits: RegistryLimits,
    timeout: Duration,
) -> Result<()> {
    for target in test_targets(&package.targets) {
        let extracted = build_test_target(metadata, package, target, limits, timeout)?;
        for bin in extracted {
            if seen.contains(&bin) {
                continue;
            }
            seen.insert(bin.clone());
            bins.push(bin);
        }
    }
    Ok(())
}

/// Select packages belonging to the workspace.
fn workspace_packages<'a>(
    packages: &'a [Package],
    workspace: &'a HashSet<&'a PackageId>,
) -> impl Iterator<Item = &'a Package> + 'a {
    packages.iter().filter(move |p| workspace.contains(&p.id))
}

/// Select test targets from a package's targets.
fn test_targets(targets: &[Target]) -> impl Iterator<Item = &Target> + '_ {
    targets
        .iter()
        .filter(|target| target.kind.iter().any(|kind| kind == &TargetKind::Test))
}

/// Report a failed test build and allow registry collection to continue.
fn handle_build_failure(package_name: &str, target_name: &str) -> Result<()> {
    let mut stderr = io::stderr();
    writeln!(
        &mut stderr,
        "warning: cargo test failed for target {target_name} in package {package_name}; skipping",
    )
    .wrap_err("failed to write warning to stderr")
}

/// Build one test target and extract its executable path.
fn build_test_target(
    metadata: &cargo_metadata::Metadata,
    package: &Package,
    target: &Target,
    limits: RegistryLimits,
    timeout: Duration,
) -> Result<Vec<PathBuf>> {
    let subject = format!("target {} in package {}", target.name, package.name);
    // Isolate the nested build from the parent's Cargo control variables:
    // under `cargo llvm-cov` the inherited `CARGO_MAKEFLAGS` jobserver and
    // `CARGO_LLVM_COV*` redirections either hang the child or corrupt the
    // coverage profile. The filtered environment also stops `cargo-bdd` from
    // building into a stale or foreign target directory. The build's own
    // coverage is incidental to the run that spawned it, so it is redirected
    // out of the caller's profile rather than merged into it.
    let fallback_target_dir = PathBuf::from(&metadata.target_directory);
    let env = nested_cargo::build_child_env(
        &fallback_target_dir,
        nested_cargo::ProfileDestination::ChildScratch,
    )
    .with_context(|| format!("failed to resolve the child environment for building {subject}"))?;
    let mut cmd = nested_cargo::cargo_command(&env, Path::new("."));
    cmd.args([
        "test",
        "--no-run",
        "--message-format=json",
        "--all-features",
        "--package",
        &package.name,
        "--test",
        &target.name,
    ]);
    let capture = run_supervised(&mut cmd, limits, timeout)
        .with_context(|| format!("failed to build test {subject}"))?;
    classify_build(&capture, package, target, &subject, limits)
}

/// Classify a supervised build result into binaries, a warning-and-skip, or an
/// error.
fn classify_build(
    capture: &ProcessCapture,
    package: &Package,
    target: &Target,
    subject: &str,
    limits: RegistryLimits,
) -> Result<Vec<PathBuf>> {
    let status = exited(&capture.child(), subject)?;
    // Forward the bounded diagnostics before classifying the exit, matching
    // the previous direct-spawn behaviour where stderr reached the operator.
    forward_diagnostics(capture);
    let stdout = complete_or_incomplete(capture, capture.stdout(), subject, limits.stream_bytes)?;
    let bins = decode_build_messages(stdout, subject, limits.record_bytes)?;
    if !status.success() {
        handle_build_failure(&package.name, &target.name)?;
        return Ok(Vec::new());
    }
    Ok(bins)
}

/// Return the child's exit status, or fail on a timeout or wait error.
fn exited<'a>(outcome: &'a ChildOutcome, subject: &str) -> Result<&'a ExitStatus> {
    match outcome {
        ChildOutcome::Exited(status) => Ok(status),
        ChildOutcome::TimedOut => bail!("{subject} timed out before finishing"),
        ChildOutcome::WaitFailed(error) => bail!("waiting for {subject} failed: {error}"),
    }
}

/// Forward the bounded stderr of a build so failures reach the operator.
fn forward_diagnostics(capture: &ProcessCapture) {
    let stderr = capture.stderr().bytes();
    if stderr.is_empty() {
        return;
    }
    let mut out = io::stderr();
    let _ = writeln!(out, "{}", String::from_utf8_lossy(stderr));
}

/// Decode a build's complete stdout into executable paths.
fn decode_build_messages(
    stdout: &[u8],
    subject: &str,
    record_limit: usize,
) -> Result<Vec<PathBuf>> {
    decode_test_binaries(stdout, record_limit)
        .map_err(|error| eyre!("failed to parse cargo message for {subject}: {error}"))
}

/// Accumulates admitted dumps while enforcing cumulative bounds.
struct Collector {
    registry: RegistryDump,
    admission: Admission,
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
        let capture = run_supervised(&mut cmd, self.limits, timeout)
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
fn handle_binary_failure<'a>(
    bin: &Path,
    capture: &ProcessCapture,
) -> Result<Option<&'a [u8]>> {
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
    match refusal.proposed {
        Some(total) => eyre!(
            "registry dump from {} exceeds its {category} budget: {total} > {}",
            bin.display(),
            refusal.limit
        ),
        None => eyre!(
            "registry {category} total from {} overflows",
            bin.display()
        ),
    }
}

