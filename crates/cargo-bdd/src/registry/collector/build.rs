//! Target selection and supervised `cargo test --no-run` builds.
//!
//! This phase selects the workspace's test targets, runs each target's build
//! through the harness supervisor, and classifies the outcome: complete stdout
//! decodes into executable paths, an ordinary failed build (non-zero exit with
//! complete streams) warns and is skipped, and an incomplete stream or
//! malformed message aborts collection.

use std::{
    collections::HashSet,
    io::{self, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use cargo_metadata::{Package, PackageId, Target, TargetKind};
use eyre::{Context, Result, eyre};
use rstest_bdd_harness::nested_cargo::{self, ProcessCapture};

use super::{
    super::{decode::decode_test_binaries, limits::RegistryLimits},
    CargoCommands,
    stream::{
        complete_or_incomplete,
        complete_stderr_or_incomplete,
        exited,
        forward_diagnostics,
        run_supervised,
    },
};

/// The bounds and command seam shared by every target build in one listing.
pub(super) struct BuildContext<'a> {
    /// The injected command source used to start each build.
    pub(super) cargo: &'a dyn CargoCommands,
    /// The workspace metadata naming the packages and test targets.
    pub(super) metadata: &'a cargo_metadata::Metadata,
    /// The stream, record and aggregate limits for the listing.
    pub(super) limits: RegistryLimits,
    /// The wall-clock bound applied to each supervised build.
    pub(super) timeout: Duration,
}

/// Return whether workspace metadata contains at least one test target.
pub(super) fn has_test_targets(metadata: &cargo_metadata::Metadata) -> bool {
    metadata.packages.iter().any(|p| {
        p.targets
            .iter()
            .any(|target| target.kind.iter().any(|kind| kind == &TargetKind::Test))
    })
}

/// Build workspace test targets and return their executable paths.
pub(super) fn build_test_binaries(context: &BuildContext<'_>) -> Result<Vec<PathBuf>> {
    let workspace: HashSet<_> = context.metadata.workspace_members.iter().collect();
    let mut bins = Vec::new();
    let mut seen = HashSet::new();
    for package in workspace_packages(&context.metadata.packages, &workspace) {
        collect_package_binaries(context, package, &mut bins, &mut seen)?;
    }
    bins.sort_by(|a, b| a.as_os_str().cmp(b.as_os_str()));
    Ok(bins)
}

/// Build all test binaries for one workspace package.
fn collect_package_binaries(
    context: &BuildContext<'_>,
    package: &Package,
    bins: &mut Vec<PathBuf>,
    seen: &mut HashSet<PathBuf>,
) -> Result<()> {
    for target in test_targets(&package.targets) {
        let extracted = build_test_target(context, package, target)?;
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

/// One selected target together with the package that owns it.
struct TargetSelection<'a> {
    /// The workspace package that owns the target.
    package: &'a Package,
    /// The selected test target.
    target: &'a Target,
    /// Diagnostic name of the target and package.
    subject: String,
}

impl<'a> TargetSelection<'a> {
    /// Name the target in diagnostics as "target NAME in package PACKAGE".
    fn new(package: &'a Package, target: &'a Target) -> Self {
        Self {
            package,
            target,
            subject: format!("target {} in package {}", target.name, package.name),
        }
    }
}

/// Build one test target and extract its executable path.
fn build_test_target(
    context: &BuildContext<'_>,
    package: &Package,
    target: &Target,
) -> Result<Vec<PathBuf>> {
    let selection = TargetSelection::new(package, target);
    let subject = &selection.subject;
    // Isolate the nested build from the parent's Cargo control variables:
    // under `cargo llvm-cov` the inherited `CARGO_MAKEFLAGS` jobserver and
    // `CARGO_LLVM_COV*` redirections either hang the child or corrupt the
    // coverage profile. The filtered environment also stops `cargo-bdd` from
    // building into a stale or foreign target directory. The build's own
    // coverage is incidental to the run that spawned it, so it is redirected
    // out of the caller's profile rather than merged into it.
    let fallback_target_dir = PathBuf::from(&context.metadata.target_directory);
    let env = nested_cargo::build_child_env(
        &fallback_target_dir,
        nested_cargo::ProfileDestination::ChildScratch,
    )
    .with_context(|| format!("failed to resolve the child environment for building {subject}"))?;
    let mut cmd = context.cargo.build_command(&env, Path::new("."));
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
    let capture = run_supervised(&mut cmd, context.limits, context.timeout, "build")
        .with_context(|| format!("failed to build test {subject}"))?;
    classify_build(&capture, &selection, context.limits)
}

/// Classify a supervised build result into binaries, a warning-and-skip, or an
/// error.
///
/// `limits` bounds both the retained stream and each decoded record.
fn classify_build(
    capture: &ProcessCapture,
    selection: &TargetSelection<'_>,
    limits: RegistryLimits,
) -> Result<Vec<PathBuf>> {
    let subject = &selection.subject;
    let status = exited(capture.child(), subject)?;
    // Forward the bounded diagnostics before classifying the exit, matching
    // the previous direct-spawn behaviour where stderr reached the operator.
    forward_diagnostics(capture);
    let stdout = complete_or_incomplete(capture, capture.stdout(), subject, limits.stream_bytes)?;
    let bins = decode_build_messages(stdout, subject, limits.record_bytes)?;
    if !status.success() {
        // A failed build is the warning-and-skip case only when its stderr is
        // also a complete stream; a descendant still holding stderr open, or
        // discarded excess, makes the operator-facing diagnostic ambiguous and
        // must abort instead of skipping silently.
        complete_stderr_or_incomplete(capture, subject, limits.stream_bytes)?;
        handle_build_failure(&selection.package.name, &selection.target.name)?;
        return Ok(Vec::new());
    }
    Ok(bins)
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
