//! The `cargo expand --version` availability probe for the macrotest refresh
//! route.
//!
//! The probe is split from the refresh decision in [`super::snapshots`] so
//! that the pure settings decision and the subprocess boundary stay apart.
//! It runs through the shared bounded supervisor, decides availability from
//! the leader's exit status alone, and uses zero retention because its stdout
//! and stderr are not read.

use std::{
    io,
    process::{Command, ExitStatus, Stdio},
    time::Duration,
};

use crate::nested_cargo;

/// Wall-clock bound for the `cargo expand --version` probe.
const EXPAND_PROBE_TIMEOUT: Duration = Duration::from_secs(300);

/// The exit status of the `cargo expand --version` availability probe.
///
/// The probe runs through [`nested_cargo::run_bounded_capture`] with zero
/// retention: availability follows the exit status alone, while spawn, wait,
/// and timeout errors propagate so callers distinguish them from an
/// unavailable subcommand.
///
/// # Errors
///
/// Returns the spawn or wait error, and a [`std::io::ErrorKind::TimedOut`]
/// error after [`EXPAND_PROBE_TIMEOUT`], with both retained prefixes. A
/// command that starts and exits non-zero is still a status.
pub(super) fn expand_probe_status() -> io::Result<ExitStatus> {
    let mut command = expand_probe_command();
    let capture = nested_cargo::run_bounded_capture(&mut command, EXPAND_PROBE_TIMEOUT, 0)?;
    probe_exit_status(&capture)
}

/// Build the `cargo expand --version` availability probe.
///
/// Offline, because the probe reads only its own version and a test run must
/// not resolve anything: the macrotest route is opt-in, but a developer who
/// enables it should still not turn a version check into a registry request.
fn expand_probe_command() -> Command {
    let mut command = Command::new("cargo");
    command
        .env("CARGO_NET_OFFLINE", "true")
        .stdin(Stdio::null())
        .args(["expand", "--version"]);
    command
}

/// Map the availability probe's capture to the exit status the refresh gate
/// consumes.
///
/// Availability follows only the leader's exit status; a spawn, wait, or
/// timeout failure has already been returned by the bounded supervisor.
///
/// # Errors
///
/// Returns an error when the capture does not hold a normal exit status.
fn probe_exit_status(capture: &nested_cargo::ProcessCapture) -> io::Result<ExitStatus> {
    capture.child().exit_status().ok_or_else(|| {
        io::Error::other(format!(
            "the `cargo expand --version` probe did not exit normally: {}",
            capture.child()
        ))
    })
}

#[cfg(test)]
mod tests {
    //! Argument and environment assertions for the expand probe.

    use std::{ffi::OsStr, process::Command};

    use super::expand_probe_command;

    #[test]
    fn the_expand_probe_runs_cargo_expand_version_offline() {
        let command: Command = expand_probe_command();
        let arguments = command
            .get_args()
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        let offline = command
            .get_envs()
            .find(|(key, _)| *key == OsStr::new("CARGO_NET_OFFLINE"))
            .and_then(|(_, value)| value);

        assert_eq!(
            command.get_program(),
            OsStr::new("cargo"),
            "the probe must run `cargo`, not another executable"
        );
        assert_eq!(
            arguments,
            ["expand", "--version"],
            "the probe must ask only for the subcommand's version"
        );
        assert_eq!(
            offline,
            Some(OsStr::new("true")),
            "the `cargo expand --version` probe must run offline"
        );
    }
}
