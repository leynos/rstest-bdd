//! Running the variant-admission fixture's bounded Cargo commands.
//!
//! The fixture commands build the scratch crate from the stable scratch root
//! with an explicit manifest path, so Cargo resolves a relative `CARGO_HOME`
//! and discovers configuration in the same directory the record key does.
//! Each spawn is capped by the shared command bound and the experiment
//! deadline, and both the attempt and its completion are filed at the command
//! boundary so an interrupted fixture command still leaves evidence.

use std::io;

use rstest_bdd_harness::nested_cargo::{
    CapturedOutput,
    Deadline,
    Instruments,
    PREPARATION_COMMAND_TIMEOUT,
    Preparation,
    PreparationSummary,
    ProcessCapture,
    cargo_command,
    count_compiling,
    prepare_now_reported,
    run_bounded_capture,
};

use super::{Fixture, IDENTITY, PACKAGE};
use crate::command::{record_attempt, record_command};

/// The bound for the next fixture Cargo spawn under `deadline`.
///
/// The smaller of the shared per-command cap and what remains of the shared
/// experiment budget; a spent deadline returns `TimedOut` before anything is
/// spawned. Split out so the cap arithmetic is testable without a Cargo build.
pub(crate) fn spawn_bound(deadline: Deadline, what: &str) -> io::Result<std::time::Duration> {
    deadline.cap(PREPARATION_COMMAND_TIMEOUT, what)
}

/// The Cargo command one fixture invocation runs.
///
/// The command starts in the preparation's working directory, the stable
/// scratch root, and names the fixture manifest explicitly. Cargo resolves a
/// relative `CARGO_HOME` and discovers configuration by walking up from the
/// command's directory, so this is the directory the record key resolves
/// against and probes the compiler from. Split out so the working directory
/// and argument order are assertable without spawning Cargo.
pub(crate) fn fixture_command(
    fixture: &Fixture,
    preparation: &Preparation,
    args: &[&str],
) -> std::process::Command {
    let mut command = cargo_command(&preparation.environment, &preparation.working_directory);
    command.args(args);
    command.args(["--manifest-path", &fixture.manifest_path()]);
    command
}

/// One fixture Cargo invocation: the fixture it builds, the preparation it
/// runs under, and the step label its report lines carry.
///
/// Grouping the three keeps [`cargo_within`]'s parameters within the
/// repository's argument limit while making the report label explicit at the
/// call site.
pub(crate) struct Invocation<'a> {
    /// The scratch fixture whose manifest the command names.
    pub(crate) fixture: &'a Fixture,
    /// The preparation whose environment and working directory the command
    /// runs with.
    pub(crate) preparation: &'a Preparation,
    /// The step name the command-boundary report records.
    pub(crate) step: &'a str,
}

/// Run one bounded `cargo` command with the preparation's environment.
///
/// Every spawn is capped by `deadline`: the smaller of the shared
/// [`PREPARATION_COMMAND_TIMEOUT`] and what is left of the 75-minute budget
/// across both experiments. A spent budget refuses to spawn and returns
/// `TimedOut`, so a wedged build is reported by name with its captured output
/// rather than as a runner slow-timeout. The invocation's step only labels the
/// command in the optional report channel; it never changes the command. The
/// attempt is recorded before the bounded wait and the completion after it, so
/// a process interrupted while a fixture command runs still leaves the attempt
/// in the report.
pub(crate) fn cargo_within(
    invocation: &Invocation<'_>,
    args: &[&str],
    deadline: Deadline,
) -> io::Result<CapturedOutput> {
    let bound = spawn_bound(deadline, &format!("cargo {}", args.join(" ")))?;
    let mut command = fixture_command(invocation.fixture, invocation.preparation, args);
    record_attempt(invocation.step, args);
    let attempt = run_bounded_capture(&mut command, bound, usize::MAX);
    let captured = match &attempt {
        Ok(capture) => captured_from_capture(capture),
        Err(error) => CapturedOutput {
            status: false,
            stdout: String::new(),
            stderr: error.to_string(),
        },
    };
    record_command(invocation.step, args, &captured);
    let capture = attempt?;
    if capture.child().succeeded() {
        return Ok(captured);
    }
    Err(io::Error::other(format!(
        "cargo {} failed:\n{}",
        args.join(" "),
        describe_capture(&capture)
    )))
}

/// Project one detailed capture into the report shape.
fn captured_from_capture(capture: &ProcessCapture) -> CapturedOutput {
    CapturedOutput {
        status: capture.child().succeeded(),
        stdout: String::from_utf8_lossy(capture.stdout().bytes()).into_owned(),
        stderr: String::from_utf8_lossy(capture.stderr().bytes()).into_owned(),
    }
}

/// Describe both retained streams and their terminal reasons for diagnostics.
pub(crate) fn describe_capture(capture: &ProcessCapture) -> String {
    format!(
        "stdout ({}):\n{}\nstderr ({}):\n{}",
        capture.stdout().terminal_description(),
        String::from_utf8_lossy(capture.stdout().bytes()),
        capture.stderr().terminal_description(),
        String::from_utf8_lossy(capture.stderr().bytes()),
    )
}

/// Prepare `preparation` and return the units its build compiled.
pub(crate) fn prepare_within(
    fixture: &Fixture,
    preparation: &Preparation,
    features: Option<&str>,
    deadline: Deadline,
) -> io::Result<usize> {
    let features = features.map(str::to_owned);
    let mut compiled = 0usize;
    prepare_now_reported(
        preparation,
        Instruments::new(|| Ok(IDENTITY.to_owned()), |_: &str| {}),
        || {
            let mut args = vec!["build", "--offline"];
            if let Some(feature) = features.as_deref() {
                args.extend(["--features", feature]);
            }
            let invocation = Invocation {
                fixture,
                preparation,
                step: &format!("prepare-{features:?}"),
            };
            let output = cargo_within(&invocation, &args, deadline)?;
            compiled = count_compiling(output.stderr.as_bytes());
            Ok(PreparationSummary {
                compiled_units: compiled,
            })
        },
    )?;
    Ok(compiled)
}

/// Evict every variant of the package, as the rebuild experiment does.
pub(crate) fn clean_package_within(
    fixture: &Fixture,
    preparation: &Preparation,
    deadline: Deadline,
) -> io::Result<CapturedOutput> {
    let invocation = Invocation {
        fixture,
        preparation,
        step: "control-clean",
    };
    cargo_within(
        &invocation,
        &["clean", "--offline", "-p", PACKAGE],
        deadline,
    )
}
