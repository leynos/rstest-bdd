//! Snapshot and refresh helpers for the `macrotest` harness suites.
//!
//! Deciding whether refresh is enabled and asserting substrings over an
//! `.expanded.rs` snapshot, kept apart from the trybuild tree management in
//! [`macrotest_support`](super) because the two do not depend on each other:
//! these read a checked-in file, while those build and locate a tree.

use std::{
    fs,
    io,
    path::Path,
    process::{Command, ExitStatus},
};

/// What the refresh route's two settings say, as a pure decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshDecision {
    /// The route was not asked for.
    NotRequested,
    /// The route was asked for and offline mode holds.
    Allowed,
    /// The route was asked for and offline mode does not hold.
    Refused,
}

/// Decide whether the refresh route may run, from the two settings.
///
/// Pure: the caller supplies the values, so the decision can be tested in both
/// directions without reading or mutating the process environment, and the
/// naming separates the query (what do the settings say) from the command
/// (panic, or start Cargo) that acts on it.
#[must_use]
pub fn refresh_decision(opted_in: bool, offline: Option<&str>) -> RefreshDecision {
    match (opted_in, offline_mode_holds_for(offline)) {
        (false, _) => RefreshDecision::NotRequested,
        (true, true) => RefreshDecision::Allowed,
        (true, false) => RefreshDecision::Refused,
    }
}

/// Whether the macrotest refresh workflow is enabled for this process.
///
/// The command half of the boundary: it reads the environment, refuses an
/// opted-in run that is not offline, and then asks whether `cargo expand` is
/// available. `macrotest` starts its own Cargo, so the refusal must be visible:
/// returning `Ok(false)` would turn an opted-in run into a silent skip.
///
/// Returns `Ok(false)` when the route was not requested, and when the probe
/// completes unsuccessfully (for example, because the subcommand is not
/// installed). Returns `Ok(true)` when the route was requested, offline mode
/// holds, and `cargo expand --version` succeeds.
///
/// # Errors
///
/// Returns the I/O error when the `cargo expand --version` probe cannot be
/// spawned, so a caller can tell a broken toolchain from a disabled route and
/// from an unavailable command. Callers that previously consumed a `bool`
/// must now apply `?` from a fallible caller, or use a contextual `expect`
/// that names `cargo expand --version` at a test boundary.
///
/// # Panics
///
/// Panics when `RSTEST_BDD_RUN_MACROTEST` is set but offline mode does not
/// hold.
///
/// # Examples
///
/// ```no_run
/// use rstest_bdd_harness::macrotest_support::snapshot_refresh_is_enabled;
///
/// match snapshot_refresh_is_enabled() {
///     Ok(true) => {
///         // Opted in, offline, and `cargo expand` is available.
///     }
///     Ok(false) => {
///         // Refresh was not requested, or the subcommand is unavailable.
///     }
///     Err(_error) => {
///         // The probe could not be spawned; treat this as a toolchain fault.
///     }
/// }
/// ```
pub fn snapshot_refresh_is_enabled() -> io::Result<bool> {
    refresh_is_enabled_with(
        opt_in_requested(),
        std::env::var(OFFLINE_KEY).ok().as_deref(),
        expand_probe_status,
    )
}

/// Apply the refresh decision to an injected probe.
///
/// Private seam: the settings arrive as values and the probe as a closure, so
/// every outcome — including a spawn failure — is reachable in a unit test
/// without mutating the process environment or starting a process. The probe
/// returns the completed command's exit status; a non-zero status reports the
/// route as unavailable rather than as a spawn error.
///
/// # Errors
///
/// Returns the probe's error unchanged when it cannot be spawned.
///
/// # Panics
///
/// Panics when the settings refuse the route; see
/// [`snapshot_refresh_is_enabled`].
fn refresh_is_enabled_with(
    opted_in: bool,
    offline: Option<&str>,
    probe: impl FnOnce() -> io::Result<ExitStatus>,
) -> io::Result<bool> {
    match refresh_decision(opted_in, offline) {
        RefreshDecision::NotRequested => Ok(false),
        RefreshDecision::Allowed => probe().map(|status| status.success()),
        RefreshDecision::Refused => panic!(concat!(
            "RSTEST_BDD_RUN_MACROTEST is set, so this run asked for the macrotest ",
            "refresh route, but `CARGO_NET_OFFLINE` is not `true`: `macrotest` starts ",
            "its own Cargo, which would resolve against the network from a test body. ",
            "Run the route with offline mode in force, or unset the opt-in variable.",
        )),
    }
}

/// The variable that puts a Cargo child in offline mode.
const OFFLINE_KEY: &str = "CARGO_NET_OFFLINE";

/// The variable that opts a run into the macrotest refresh workflow.
const OPT_IN_KEY: &str = "RSTEST_BDD_RUN_MACROTEST";

/// Whether the caller asked for the refresh workflow.
fn opt_in_requested() -> bool { std::env::var_os(OPT_IN_KEY).is_some() }

/// Whether *value* names offline mode, for any configuration value.
fn offline_mode_holds_for(value: Option<&str>) -> bool { matches!(value, Some("true" | "1")) }

/// The exit status of the `cargo expand --version` availability probe.
///
/// # Errors
///
/// Returns the spawn error when the probe cannot be started; a command that
/// starts and exits non-zero is still a status.
fn expand_probe_status() -> io::Result<ExitStatus> {
    expand_probe_command().output().map(|output| output.status)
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
        .args(["expand", "--version"]);
    command
}

/// Reads a snapshot file at `path`, panicking with file context on failure.
fn read_snapshot(path: &Path) -> String {
    match fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(err) => panic!("failed to read snapshot {}: {err}", path.display()),
    }
}

/// Asserts that every needle appears at least once in the snapshot at `path`.
///
/// # Panics
///
/// Panics if `path` cannot be read (I/O error), or if any needle is absent
/// from the snapshot contents.
pub fn assert_snapshot_contains(path: &Path, needles: &[&str]) {
    let contents = read_snapshot(path);
    let missing = needles
        .iter()
        .copied()
        .filter(|needle| !contents.contains(needle))
        .collect::<Vec<_>>();
    assert!(
        missing.is_empty(),
        "expected {} to contain {missing:?}",
        path.display(),
    );
}

/// Asserts that `needle` does not appear anywhere in the snapshot at `path`.
///
/// # Panics
///
/// Panics if `path` cannot be read (I/O error), or if `needle` is found in
/// the snapshot contents.
pub fn assert_snapshot_omits(path: &Path, needle: &str) {
    let contents = read_snapshot(path);
    assert!(
        !contents.contains(needle),
        "expected {} to omit {needle:?}",
        path.display(),
    );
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

#[cfg(test)]
mod offline_gate {
    //! The refresh route's pure decision, in every direction.

    use super::{RefreshDecision, refresh_decision};

    #[test]
    fn offline_mode_accepts_both_documented_spellings() {
        assert_eq!(
            refresh_decision(true, Some("true")),
            RefreshDecision::Allowed
        );
        assert_eq!(refresh_decision(true, Some("1")), RefreshDecision::Allowed);
    }

    #[test]
    fn offline_mode_rejects_everything_else() {
        for value in [None, Some(""), Some("false"), Some("0"), Some("TRUE")] {
            assert_eq!(
                refresh_decision(true, value),
                RefreshDecision::Refused,
                "{value:?} must not count as offline"
            );
        }
    }

    #[test]
    fn an_unrequested_route_is_neither_allowed_nor_refused() {
        for value in [None, Some("true"), Some("false")] {
            assert_eq!(
                refresh_decision(false, value),
                RefreshDecision::NotRequested,
                "an unopted run must not depend on the offline setting"
            );
        }
    }
}

#[cfg(test)]
mod probe {
    //! The refresh gate over an injected probe, in every outcome.
    //!
    //! The public function reads the process environment, so these cases
    //! supply the settings as values and the probe as a closure. A spawn
    //! failure is an original `io::Error`, and a completed exit is a synthetic
    //! `process::ExitStatus` built with the platform's own encoding, so no
    //! outcome needs a process or a change to the environment.

    use std::io;

    use super::refresh_is_enabled_with;

    #[test]
    fn an_unrequested_route_never_probes() -> io::Result<()> {
        let enabled = refresh_is_enabled_with(false, None, || {
            panic!("an unrequested route must not probe `cargo expand`")
        })?;
        assert!(
            !enabled,
            "an unrequested route must report refresh disabled without probing"
        );
        Ok(())
    }

    #[test]
    fn a_spawn_failure_is_returned_rather_than_reported_unavailable() {
        let error = refresh_is_enabled_with(true, Some("true"), || {
            Err(io::Error::other("synthetic spawn refusal"))
        })
        .expect_err("a spawn failure must reach the caller");
        assert_eq!(
            error.kind(),
            io::ErrorKind::Other,
            "the original I/O error must be preserved: {error}"
        );
        assert!(
            error.to_string().contains("synthetic spawn refusal"),
            "the caller must see the probe's own message: {error}"
        );
    }

    #[test]
    #[should_panic(expected = "RSTEST_BDD_RUN_MACROTEST is set")]
    fn an_opted_in_route_without_offline_mode_refuses() {
        refresh_is_enabled_with(true, Some("false"), || {
            panic!("a refused route must not probe `cargo expand`")
        })
        .expect_err("an opted-in route without offline mode must refuse");
    }

    #[cfg(any(unix, windows))]
    mod status {
        //! A completed probe's exit status, built without a process.
        //!
        //! The two outcomes the gate must tell apart are a successful exit and
        //! a non-zero one. No portable constructor builds either status, so the
        //! fixture uses the encoding of the platform the test runs on.

        use std::{io, process::ExitStatus};

        use rstest::rstest;

        use super::super::refresh_is_enabled_with;

        /// Build the status of a probe that exited with `code`.
        #[cfg(unix)]
        fn exit_status(code: u32) -> ExitStatus {
            use std::os::unix::process::ExitStatusExt as _;

            let Ok(code) = i32::try_from(code) else {
                panic!("a test exit code must fit in an i32");
            };
            // A normal exit stores its code in the high byte of the wait
            // status, not in the low byte.
            ExitStatus::from_raw(code << 8)
        }

        /// Build the status of a probe that exited with `code`.
        #[cfg(windows)]
        fn exit_status(code: u32) -> ExitStatus {
            use std::os::windows::process::ExitStatusExt as _;

            ExitStatus::from_raw(code)
        }

        #[rstest]
        #[case::success(0, true)]
        #[case::non_zero_exit(1, false)]
        fn a_completed_probe_status_decides_whether_refresh_is_enabled(
            #[case] code: u32,
            #[case] expected: bool,
        ) -> io::Result<()> {
            let enabled = refresh_is_enabled_with(true, Some("true"), || Ok(exit_status(code)))?;
            assert_eq!(
                enabled, expected,
                "`cargo expand --version` exiting with {code} must report refresh {expected}"
            );
            Ok(())
        }
    }
}
