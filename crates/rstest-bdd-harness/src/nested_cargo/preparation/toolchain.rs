//! Identifying the toolchain a preparation stamp is valid against.
//!
//! The fingerprint records this identity so a changed compiler, Cargo or host
//! invalidates every stamp. Both probes need a subprocess, and they live in
//! their own module for exactly that reason: the query that composes the
//! fingerprint stays free of process execution, while the two probes that must
//! run are visible as a single boundary here.
//!
//! Cargo's own identity is not enough. Cargo selects the compiler
//! independently — `RUSTC`, `CARGO_BUILD_RUSTC`, a `build.rustc`
//! configuration, and a `rustup` toolchain all choose it — and fingerprints
//! that compiler separately, so a compiler that changes at a fixed path leaves
//! `cargo -vV` reporting the same text. A stamp written before such a change
//! would then admit a timed assertion whose first nested build recompiled the
//! dependency graph inside its own deadline, which is the failure this module
//! exists to prevent. The compiler is therefore probed in its own right, with
//! the selector resolution Cargo applies; see [`selection`].
//!
//! The identity is the probe's complete `-vV` output as printed. Cargo hashes
//! the complete `rustc -vV` output, including trailing output, in its own
//! rebuild fingerprint, so recording only `release`, `commit-hash` and `host`
//! would miss a replacement that changes another reported line; the two
//! identities must move together. A replacement whose complete output is
//! identical is indistinguishable to this probe and to Cargo's fingerprint
//! alike, so the guarantee covers a changed reported toolchain identity, not
//! byte-level differences in the executable.

use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use super::{super::NestedCargoEnv, deadline::Deadline};

mod selection;

use selection::select;

/// The Cargo probe's label.
const CARGO: &str = "cargo";
/// The compiler probe's label, and the compiler's file name.
const RUSTC: &str = "rustc";

/// Wall-clock bound on one `-vV` probe.
///
/// Sized for a probe rather than a build: an honest `-vV` is milliseconds, and
/// the point is to turn a stalled shim into a named failure. The nested build
/// bound is 300 s because a build has real work to do; a probe that needs even
/// a sixtieth of that is not a probe that is going to finish.
const PROBE_TIMEOUT: Duration = Duration::from_secs(60);

/// Identify the toolchain that produces the prepared artefacts.
///
/// Both halves are probed with `-vV` under `environment`, the filtered
/// environment the nested builds themselves receive, so neither Cargo's
/// selection nor a toolchain override is read from the parent's environment
/// instead of the child's.
///
/// The two identities occupy separate lines, and the fingerprint escapes the
/// joined text onto one line, so a third value cannot be forged from inside
/// either identity. Joining them with a space would let a pair and a single
/// value compose the same text, which is the ambiguity the separation avoids.
///
/// # Errors
///
/// Returns an error when either probe cannot be run, exits non-zero, or prints
/// none of the three identity fields.
pub(super) fn toolchain_identity(
    environment: &NestedCargoEnv,
    working_directory: &Path,
) -> io::Result<String> {
    toolchain_identity_within(environment, working_directory, None)
}

/// [`toolchain_identity`] charged against a shared [`Deadline`].
///
/// The deadline is only meaningful to a caller that also pays for other
/// subprocesses in the same budget — the timed CLI test's closure query, for
/// instance. A caller with nothing else to run passes `None` and gets the
/// per-probe limit alone, which is what every other family wants: their gate
/// has no period of its own to overrun.
///
/// Each probe is bounded by whichever is sooner, the deadline's remainder or
/// [`PROBE_TIMEOUT`], and a deadline already spent returns before the second
/// probe is spawned. That ordering is the point of the type: the compiler probe
/// is the one a spent budget used to reach.
///
/// # Errors
///
/// As [`toolchain_identity`], plus [`io::ErrorKind::TimedOut`] when the
/// deadline is spent before a probe can start.
pub(super) fn toolchain_identity_within(
    environment: &NestedCargoEnv,
    working_directory: &Path,
    deadline: Option<Deadline>,
) -> io::Result<String> {
    let scene = Scene {
        environment,
        working_directory,
    };
    identity_with(Path::new(env!("CARGO")), &scene, deadline)
}

/// Probe `cargo` and then the compiler, both against one `deadline`.
///
/// Split from [`toolchain_identity_within`] so the hand-off between the two
/// probes can be driven with a controlled Cargo: the production caller always
/// passes `env!("CARGO")`, which answers in milliseconds and so can never show
/// that a slow first probe leaves the second less time.
fn identity_with(
    cargo: &Path,
    scene: &Scene<'_>,
    deadline: Option<Deadline>,
) -> io::Result<String> {
    let selected = select(scene.environment, scene.working_directory)?;
    let cargo = probe(&Probe::new(CARGO, cargo), scene, &[], deadline)?;
    // Cargo applies the merged `[env]` configuration to the `rustc -vV`
    // invocation it fingerprints; the probe must see the same environment.
    let compiler = probe(
        &Probe::new(RUSTC, &selected.compiler),
        scene,
        &selected.environment,
        deadline,
    )?;
    Ok(compose_identity(&cargo, &compiler))
}

/// Join the two probed identities into the text the fingerprint records.
///
/// Separated from the probes so the shape can be asserted without spawning
/// anything, and so each value goes through one escape rule rather than two
/// spellings of it.
fn compose_identity(cargo: &str, compiler: &str) -> String {
    format!("{CARGO}: {cargo}\n{RUSTC}: {compiler}")
}

/// The conditions a `-vV` probe runs under.
///
/// Bundled because they are never chosen separately: the probe must see the
/// filtered environment the nested build receives *and* start in the directory
/// that build runs in, or it answers about a different toolchain than the one
/// its identity is recorded against. Passing them as one value keeps the two
/// halves from drifting apart at a call site that supplied only one.
struct Scene<'a> {
    /// The filtered environment the nested build receives.
    environment: &'a NestedCargoEnv,
    /// The directory the nested build runs in.
    working_directory: &'a Path,
}

/// One program to probe.
///
/// The label and the executable always travel together: the label names the
/// probe in diagnostics, and pairing them keeps a call site from labelling one
/// executable with the other's name.
struct Probe<'a> {
    /// The label naming this probe in errors.
    label: &'static str,
    /// The executable to invoke with `-vV`.
    executable: &'a Path,
}

impl<'a> Probe<'a> {
    /// A probe of `executable`, named `label` in diagnostics.
    fn new(label: &'static str, executable: &'a Path) -> Self { Self { label, executable } }
}

/// Run one `-vV` probe under `scene`.
///
/// The probe receives exactly the filtered environment the nested build
/// receives: [`NestedCargoEnv::apply_to`] clears the inherited one first. That
/// is what makes it identify the *child's* compiler. A variable this process
/// happens to set but the child will not see — `RUSTC`, `RUSTUP_TOOLCHAIN`, a
/// `PATH` entry — must not decide what is probed, and a variable the child
/// omits must not be supplied from here. `HOME`/`USERPROFILE` are usually in
/// the filtered environment, so a `rustup` shim still finds its toolchains; if
/// the child omits them, Cargo's child omits them too, and the probe matches
/// that rather than reading an unrelated home.
///
/// The probe runs from `working_directory`, the directory the nested build
/// runs in, for the same reason: Cargo resolves a relative `RUSTC` and a
/// relative `CARGO_HOME` against the command's directory, and a plain
/// `rustc` on `PATH` is usually a `rustup` shim that selects its toolchain
/// from the `rust-toolchain.toml` it finds by walking up from there. A probe
/// left in this process's directory would answer for a different toolchain
/// than the build it is supposed to describe — and a shim with no toolchain
/// file above the test binary's directory fails outright, taking every
/// preparation with it.
///
/// The program is given as a path wherever it can be, so neither the parent's
/// nor the child's filtered `PATH` has to find it.
///
/// `extra_environment` is Cargo's merged `[env]` configuration. Cargo applies
/// it to the `rustc -vV` invocation it fingerprints, so the compiler probe must
/// see the same values; the Cargo probe passes none. The values override the
/// child environment because `[env]` is applied after Cargo has received it,
/// and the caller has already filtered out entries whose `force` rule leaves
/// the child's value in place.
fn probe(
    probe: &Probe<'_>,
    scene: &Scene<'_>,
    extra_environment: &[(OsString, OsString)],
    deadline: Option<Deadline>,
) -> io::Result<String> {
    // Resolved before the command is built, so a spent budget reports the
    // deadline rather than spawning a process with no time to run.
    let bound = probe_bound(deadline, probe.label)?;
    let mut command = Command::new(probe.executable);
    command.arg("-vV");
    // Started in a directory that exists on the cold run as well as every warm
    // one; see [`probe_directory`] for why the inherited directory is not it.
    if let Some(directory) = probe_directory(scene.working_directory) {
        command.current_dir(directory);
    }
    scene.environment.apply_to(&mut command);
    for (key, value) in extra_environment {
        command.env(key, value);
    }
    // Bounded rather than `output()`, because these probes run inside every
    // timed test body: `lifecycle` asks for the identity on each gate. A
    // `rustup` shim that resolves its toolchain over the network, or a
    // compiler on a stalled mount, would otherwise hang the test and let the
    // runner report its own timeout instead of naming the probe. `-vV` is a
    // few milliseconds' work on any healthy host, so the bound is generous
    // against real work and still far below the runner's.
    let capture =
        super::super::run_bounded_capture(&mut command, bound, usize::MAX).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!(
                    "cannot run `{} -vV` at {}: {error}",
                    probe.label,
                    probe.executable.display()
                ),
            )
        })?;
    let Some(stdout) = capture.stdout().complete_bytes() else {
        return Err(probe_incomplete_error(probe, &capture));
    };
    let stdout = String::from_utf8(stdout.to_vec()).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "`{} -vV` at {} did not print UTF-8: {error}",
                probe.label,
                probe.executable.display()
            ),
        )
    })?;
    identity_from(probe.label, capture.child().succeeded(), &stdout)
}

/// Build the error for a probe whose stdout did not end in a timely EOF.
///
/// Retained bytes are kept for diagnosis, but only completeness permits
/// parsing them as the whole version report.
fn probe_incomplete_error(probe: &Probe<'_>, capture: &super::super::ProcessCapture) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!(
            concat!(
                "`{} -vV` at {} did not produce a complete stdout ({}; ",
                "{} bytes retained; excess discarded: {}); ",
                "stdout supplied: {}; stderr ({}): {}"
            ),
            probe.label,
            probe.executable.display(),
            capture.stdout().terminal_description(),
            capture.stdout().bytes().len(),
            capture.stdout().discarded_excess(),
            String::from_utf8_lossy(capture.stdout().bytes()),
            capture.stderr().terminal_description(),
            String::from_utf8_lossy(capture.stderr().bytes()),
        ),
    )
}

/// The directory a `-vV` probe runs in.
///
/// The probe must start where the nested build will, because a `rustup` shim
/// picks its toolchain from the `rust-toolchain.toml` it finds by walking up
/// from there. On the cold run that directory does not exist yet — the
/// preparation creates the tree it stamps — and a missing directory is no
/// reason to refuse the identity, so something has to stand in for it.
///
/// What must not stand in is this process's own directory, which is what an
/// unconditional `current_dir` refusal leaves the command with. The two
/// directories need not share an ancestry: this process may run in a workspace
/// whose pin is not the fixture's, or outside any pinned tree at all. The walk
/// would then select a different toolchain cold than warm, and the stamp
/// written from it would name a compiler the nested build never runs — the
/// timed gate would then either refuse its own stamp or admit a tree built by
/// a compiler it never identified.
///
/// The nearest ancestor that *does* exist is the answer instead. It is the
/// deepest directory the shim would actually have visited on a warm run, so
/// the toolchain file it resolves is the same one, and the only difference is
/// the absent components that no walk can descend through yet. `None`, which
/// happens only when nothing resolves including the filesystem root, leaves
/// the command in the inherited directory: that is the last resort it used to
/// be for every cold run, not the rule.
pub(super) fn probe_directory(working_directory: &Path) -> Option<PathBuf> {
    if super::authority::is_dir(working_directory) {
        return Some(working_directory.to_path_buf());
    }
    working_directory
        .ancestors()
        .skip(1)
        .find(|ancestor| super::authority::is_dir(ancestor))
        .map(Path::to_path_buf)
}

/// The wall-clock bound for one `-vV` probe.
///
/// Split from [`probe`] so the rule the shared deadline exists for is
/// assertable without spawning anything: `None` is the per-probe limit alone,
/// and `Some(deadline)` is the smaller of that limit and what the budget has
/// left, refusing outright when nothing remains. A caller that asked the
/// budget first and then substituted the per-probe limit would reintroduce the
/// slow-success failure this split exists to prevent.
///
/// # Errors
///
/// As [`Deadline::cap`]: [`io::ErrorKind::TimedOut`] naming the probe when the
/// budget is spent.
pub(super) fn probe_bound(deadline: Option<Deadline>, program: &str) -> io::Result<Duration> {
    deadline.map_or(Ok(PROBE_TIMEOUT), |deadline| {
        deadline.cap(PROBE_TIMEOUT, &format!("`{program} -vV`"))
    })
}

/// The identity text from a completed `-vV` invocation.
///
/// The whole verbose output is kept, byte for byte, because Cargo hashes the
/// complete `rustc -vV` output in its own rebuild fingerprint. Recording only
/// the release, commit-hash and host lines would miss a replacement that
/// changes another reported line — an LLVM version, for example — while
/// leaving those three identical, and the stamp would survive a change Cargo's
/// fingerprint notices. Trailing output is preserved for the same reason:
/// trimming would make one trailing newline and two compose the same identity.
///
/// Split from the spawn so the complete text, the non-zero exit and the usable
/// output are all reachable from a test: `-vV` succeeds on every host that can
/// build this crate, so a test that only called the probe could never show that
/// a *failure* is reported rather than replaced by a placeholder. Taking the
/// exit flag rather than a `process::ExitStatus` keeps the fixture portable — a
/// synthetic non-zero status cannot be built on Windows.
///
/// # Errors
///
/// Returns an error when `success` is false or `text` names none of the three
/// fields, so a successful probe that printed nothing usable is still refused
/// rather than recorded as an empty identity.
pub(super) fn identity_from(program: &str, success: bool, text: &str) -> io::Result<String> {
    if !success {
        return Err(io::Error::other(format!(
            "`{program} -vV` failed; the toolchain cannot be identified, so no preparation stamp \
             can be trusted against it"
        )));
    }
    let has_identity_line = text.lines().any(|line| {
        line.starts_with("release:")
            || line.starts_with("commit-hash:")
            || line.starts_with("host:")
    });
    if !has_identity_line {
        return Err(io::Error::other(format!(
            "`{program} -vV` printed no release, commit-hash or host line; the toolchain cannot \
             be identified, so no preparation stamp can be trusted against it"
        )));
    }
    Ok(text.to_owned())
}

#[cfg(test)]
mod tests;
