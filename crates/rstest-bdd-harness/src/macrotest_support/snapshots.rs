//! Snapshot and refresh helpers for the `macrotest` harness suites.
//!
//! Deciding whether refresh is enabled and asserting substrings over an
//! `.expanded.rs` snapshot, kept apart from the trybuild tree management in
//! [`macrotest_support`](super) because the two do not depend on each other:
//! these read a checked-in file, while those build and locate a tree.

use std::{fs, path::Path, process::Command};

/// Returns `true` when the macrotest refresh workflow is enabled.
///
/// The workflow requires the `RSTEST_BDD_RUN_MACROTEST` environment variable
/// to be set, the `cargo expand` subcommand to be available, and offline mode
/// to already hold. All three must agree for `macrotest::expand_without_refresh`
/// to produce a useful comparison against the checked-in `.expanded.rs` files.
///
/// The offline condition is not decoration. `macrotest` starts its own Cargo,
/// which inherits this process's environment, so a run that reached it with
/// `CARGO_NET_OFFLINE=false` set would resolve against the network from a test
/// body — the one thing this repository's test contract forbids. The default
/// in `.cargo/config.toml` supplies `true`; an explicit override therefore
/// skips this opt-in route rather than defeating the contract, and no test
/// needs to mutate the process environment to enforce it.
/// # Panics
///
/// Panics when `RSTEST_BDD_RUN_MACROTEST` is set but offline mode does not
/// hold. Silently returning `false` would turn an opted-in run into a skipped
/// one, and a skipped snapshot comparison looks exactly like a passing one.
#[must_use]
pub fn snapshot_refresh_is_enabled() -> bool {
    if std::env::var_os("RSTEST_BDD_RUN_MACROTEST").is_none() {
        return false;
    }
    assert!(
        opt_in_is_usable(true, std::env::var("CARGO_NET_OFFLINE").ok().as_deref()),
        concat!(
            "RSTEST_BDD_RUN_MACROTEST is set, so this run asked for the macrotest ",
            "refresh route, but `CARGO_NET_OFFLINE` is not `true`: `macrotest` starts ",
            "its own Cargo, which would resolve against the network from a test body. ",
            "Run the route with offline mode in force, or unset the opt-in variable.",
        )
    );
    cargo_expand_is_available()
}

/// Whether *value* names offline mode, for any configuration value.
///
/// Split from the environment read so both directions are testable without
/// mutating the process environment, which the workspace forbids.
fn offline_mode_holds_for(value: Option<&str>) -> bool { matches!(value, Some("true" | "1")) }

/// Enforce the opt-in's offline precondition for any (opt-in, value) pair.
///
/// The decision is a pure function for the same reason: the rejection is the
/// half that matters and it can only be exercised by supplying the values.
fn opt_in_is_usable(opted_in: bool, value: Option<&str>) -> bool {
    !opted_in || offline_mode_holds_for(value)
}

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
    //! The refresh route's offline precondition.

    #[test]
    fn an_unopted_run_reports_disabled() {
        // `RSTEST_BDD_RUN_MACROTEST` is not set for the ordinary suite, so the
        // predicate returns before it inspects the offline setting. Both this
        // case and the contract test's "process is offline" case cover the
        // predicate without mutating the environment.
        if std::env::var_os("RSTEST_BDD_RUN_MACROTEST").is_none() {
            assert!(!super::snapshot_refresh_is_enabled());
        }
    }

    #[test]
    fn offline_mode_accepts_both_documented_spellings() {
        assert!(super::offline_mode_holds_for(Some("true")));
        assert!(super::offline_mode_holds_for(Some("1")));
    }

    #[test]
    fn offline_mode_rejects_everything_else() {
        for value in [None, Some(""), Some("false"), Some("0"), Some("TRUE")] {
            assert!(
                !super::offline_mode_holds_for(value),
                "{value:?} must not count as offline"
            );
        }
    }

    #[test]
    fn an_opted_in_run_without_offline_mode_is_unusable() {
        // The rejection that turns a silent skip into a visible failure.
        assert!(!super::opt_in_is_usable(true, None));
        assert!(!super::opt_in_is_usable(true, Some("false")));
        assert!(super::opt_in_is_usable(true, Some("true")));
        assert!(super::opt_in_is_usable(false, None));
    }
}
