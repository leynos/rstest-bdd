//! Snapshot and refresh helpers for the `macrotest` harness suites.
//!
//! Deciding whether refresh is enabled and asserting substrings over an
//! `.expanded.rs` snapshot, kept apart from the trybuild tree management in
//! [`macrotest_support`](super) because the two do not depend on each other:
//! these read a checked-in file, while those build and locate a tree.

use std::{fs, path::Path, process::Command};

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
/// returning `false` would turn an opted-in run into a silent skip.
///
/// # Panics
///
/// Panics when `RSTEST_BDD_RUN_MACROTEST` is set but offline mode does not
/// hold.
#[must_use]
pub fn snapshot_refresh_is_enabled() -> bool {
    let decision = refresh_decision(
        opt_in_requested(),
        std::env::var(OFFLINE_KEY).ok().as_deref(),
    );
    match decision {
        RefreshDecision::NotRequested => false,
        RefreshDecision::Allowed => cargo_expand_is_available(),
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

/// Whether the `cargo expand` subcommand is available.
fn cargo_expand_is_available() -> bool {
    expand_probe_command()
        .output()
        .is_ok_and(|output| output.status.success())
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
    fn the_expand_probe_runs_offline() {
        let command: Command = expand_probe_command();
        let offline = command
            .get_envs()
            .find(|(key, _)| *key == OsStr::new("CARGO_NET_OFFLINE"))
            .and_then(|(_, value)| value);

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
