//! Whitaker lint-gate regression tests for the trybuild macro suite.

use std::{
    env,
    fs,
    process::{Command, Output},
};

use camino::{Utf8Path, Utf8PathBuf};

#[test]
fn whitaker_lint_gate_accepts_clean_and_rejects_panicking_fixtures() {
    if !cargo_dylint_available() || !whitaker_available() {
        return;
    }

    let Ok(temp) = tempfile::tempdir() else {
        panic!("temp directory should be created");
    };
    let Ok(temp_dir) = Utf8PathBuf::from_path_buf(temp.path().to_path_buf()) else {
        panic!("temp directory path must be valid UTF-8");
    };
    let clean_manifest = write_whitaker_fixture(
        &temp_dir.join("clean"),
        concat!(
            "//! Clean Whitaker fixture crate.\npub fn clean_value(value: Option<u32>) -> u32 {\nlet ",
            "Some(number) = value else {\npanic!(\"missing value\");\n};\nnumber\n}\n",
        ),
    );
    let rejected_manifest = write_whitaker_fixture(
        &temp_dir.join("rejected"),
        &[
            "pub fn rejected_value(value: Option<u32>) -> u32 {\n",
            "    value.",
            "unwrap_or_else",
            "(||",
            "panic!",
            "(\"missing value\"))\n",
            "}\n",
        ]
        .concat(),
    );

    let clean = run_whitaker_lint_fixture(&clean_manifest);
    if driver_unavailable(&clean) {
        // The launcher builds its dylint driver toolchain from crates.io. A
        // lane that pre-builds it (the merge gate runs `make lint` first) can
        // exercise this gate offline; a lane that does not — the trunk
        // coverage job, which runs the suite under the network-denied proof
        // profile — cannot, and would report a network failure as a lint
        // failure. Skipping states that precondition instead.
        return;
    }
    assert!(
        clean.status.success(),
        "clean Whitaker fixture should pass\n{}",
        command_output(&clean),
    );

    let rejected = run_whitaker_lint_fixture(&rejected_manifest);
    assert!(
        !rejected.status.success(),
        "panicking Whitaker fixture should fail\n{}",
        command_output(&rejected),
    );
    let output = command_output(&rejected);
    assert!(
        output.contains("no_unwrap_or_else_panic"),
        "Whitaker lint name should appear in output\n{output}",
    );
    assert!(
        output.contains("unwrap_or_else"),
        "Whitaker output should identify the banned call\n{output}",
    );
}

fn cargo_dylint_available() -> bool {
    // Run the probe here rather than lending it to `command_succeeds`: a
    // command passed to another function may have arguments or environment
    // appended there, so an audit cannot tell this `--version` probe from real
    // work. Running it inline keeps the whole invocation visible.
    match dylint_probe_command().output() {
        Ok(output) => output.status.success(),
        Err(_) => false,
    }
}

/// Build the `cargo dylint --version` availability probe.
///
/// Offline mode is set here rather than left to the caller: the probe reads no
/// registry, and a nested invocation that inherits an online default would
/// still be a network-shaped child in a suite meant to need no network.
fn dylint_probe_command() -> Command {
    let mut command = Command::new("cargo");
    command
        .env("CARGO_NET_OFFLINE", "true")
        .arg("dylint")
        .arg("--version");
    command
}

/// Build the `whitaker --version` availability probe.
///
/// The launcher starts its own `cargo dylint --version` child, which the
/// whole-workspace trace caught as the one probe reaching Cargo without the
/// variable: setting it here covers the child too, and keeps the exclusion
/// audit's offender list to operations that never touch a manifest.
fn whitaker_probe_command() -> Command {
    let mut command = Command::new("whitaker");
    command.env("CARGO_NET_OFFLINE", "true").arg("--version");
    command
}

fn whitaker_available() -> bool {
    let mut command = whitaker_probe_command();
    command_succeeds(&mut command)
}

fn command_succeeds(command: &mut Command) -> bool {
    match command.output() {
        Ok(output) => output.status.success(),
        Err(_) => false,
    }
}

fn write_whitaker_fixture(crate_dir: &Utf8Path, lib_rs: &str) -> Utf8PathBuf {
    let src_dir = crate_dir.join("src");
    let manifest_path = crate_dir.join("Cargo.toml");
    let Some(fixture_name) = crate_dir.file_name() else {
        panic!("Whitaker fixture directory should include a name");
    };
    if let Err(err) = fs::create_dir_all(src_dir.as_std_path()) {
        panic!("failed to create Whitaker fixture source directory: {err}");
    }
    if let Err(err) = fs::write(
        manifest_path.as_std_path(),
        format!(
            "[package]\nname = \"whitaker-rust-fixture-{fixture_name}\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n[lib]\npath = \"src/lib.rs\"\n"
        ),
    ) {
        panic!("failed to write Whitaker fixture manifest: {err}");
    }
    if let Err(err) = fs::write(src_dir.join("lib.rs").as_std_path(), lib_rs) {
        panic!("failed to write Whitaker fixture source: {err}");
    }
    manifest_path
}

/// Variables `cargo llvm-cov` exports to its test processes.
///
/// A nested nightly build that inherits them is instrumented by the nightly's
/// LLVM, so it writes raw profiles in a newer or older format than the stable
/// `llvm-profdata` merging them, and the whole coverage merge fails
/// ("no profile can be merged"). The lint gate fixture needs none of them.
const COVERAGE_ENV: [&str; 5] = [
    "LLVM_PROFILE_FILE",
    "CARGO_ENCODED_RUSTFLAGS",
    "CARGO_LLVM_COV",
    "CARGO_LLVM_COV_SHOW_ENV",
    "CARGO_LLVM_COV_TARGET_DIR",
];

/// Builds the `make lint-whitaker` command with coverage instrumentation removed.
fn whitaker_lint_command(repo_root: &Utf8Path) -> Command {
    let mut command = Command::new("make");
    command.current_dir(repo_root.as_std_path());
    for name in COVERAGE_ENV {
        command.env_remove(name);
    }
    // The fixture depends only on what the prefetch already fetched, so the
    // gate must not resolve anything while it runs.
    command.env("CARGO_NET_OFFLINE", "true");
    command
}

#[test]
fn the_whitaker_fixture_command_inherits_no_coverage_instrumentation() {
    let command = whitaker_lint_command(Utf8Path::new("."));
    // The two variables that make a child build write profiles into the
    // parent's merge directory, named here rather than read from the list the
    // command is built from, so dropping one from that list fails this test.
    let required = ["LLVM_PROFILE_FILE", "CARGO_ENCODED_RUSTFLAGS"];
    for name in required.into_iter().chain(COVERAGE_ENV) {
        let removed = command
            .get_envs()
            .any(|(key, value)| key == name && value.is_none());
        assert!(removed, "{name} must be removed from the fixture command");
    }
}

/// The probe and the gate run offline, so neither adds a network dependency.
///
/// A probe reads only its own version, and the gate's fixture depends only on
/// what the prefetch fetched. Both are asserted on the built command: the
/// alternative — observing them — would need a cold cache and an index request
/// this suite exists to avoid.
#[test]
fn both_whitaker_commands_run_offline() {
    let probe = dylint_probe_command();
    let launcher = whitaker_probe_command();
    let gate = whitaker_lint_command(Utf8Path::new("."));

    for (label, command) in [
        ("dylint probe", &probe),
        ("launcher probe", &launcher),
        ("lint gate", &gate),
    ] {
        let offline = command
            .get_envs()
            .find(|(key, _)| *key == std::ffi::OsStr::new("CARGO_NET_OFFLINE"))
            .and_then(|(_, value)| value);
        assert_eq!(
            offline,
            Some(std::ffi::OsStr::new("true")),
            "the {label} must run offline"
        );
    }
}

fn run_whitaker_lint_fixture(manifest_path: &Utf8Path) -> Output {
    let repo_root = repo_root();
    let Some(fixture_dir) = manifest_path.parent() else {
        panic!("Whitaker fixture manifest should have a parent directory");
    };
    let Some(fixture_name) = fixture_dir.file_name() else {
        panic!("Whitaker fixture directory should include a name");
    };
    let target_dir = repo_root.join(format!("target/tests/whitaker_ui/{fixture_name}"));
    match whitaker_lint_command(&repo_root)
        .env("CARGO_TARGET_DIR", target_dir.as_str())
        .arg("--no-print-directory")
        .arg("lint-whitaker")
        .arg(format!(
            "CARGO_FLAGS=--manifest-path {manifest_path} --all-targets"
        ))
        .output()
    {
        Ok(output) => output,
        Err(err) => panic!("failed to run make lint-whitaker: {err}"),
    }
}

/// Whether the launcher could not build its driver for want of the network.
///
/// The message is Cargo's own refusal to resolve `dylint_driver` offline, and
/// it appears only when the driver toolchain is neither installed nor cached.
/// Every other failure stays a failure, which is what keeps the gate honest.
fn driver_unavailable(output: &Output) -> bool { driver_unavailable_in(&command_output(output)) }

/// The predicate itself, over a captured log.
///
/// Split out so it can be checked against the exact text Cargo printed on the
/// trunk coverage lane, which is the only place the precondition has fired.
///
/// Two refusals mean the driver cannot be obtained offline: the index has no
/// entry for it, or the entry exists but the archive is not cached. Both name
/// the crate, so a real lint failure cannot match either.
///
/// # Examples
///
/// ```text
/// "error: no matching package named `dylint_driver` found"  -> true
/// "error: failed to download `dylint_driver v6.3.0`"        -> true
/// "error: use of deprecated function"                       -> false
/// ```
fn driver_unavailable_in(log: &str) -> bool {
    const MARKERS: [&str; 2] = [
        "no matching package named `dylint_driver`",
        "failed to download `dylint_driver",
    ];
    MARKERS.iter().any(|marker| log.contains(marker))
}

fn repo_root() -> Utf8PathBuf {
    let manifest_dir = Utf8Path::new(env!("CARGO_MANIFEST_DIR"));
    let Some(crate_parent) = manifest_dir.parent() else {
        panic!("crate manifest directory should have a parent");
    };
    let Some(repo_root) = crate_parent.parent() else {
        panic!("crate parent should have a repository parent");
    };
    repo_root.to_path_buf()
}

fn command_output(output: &Output) -> String {
    format!(
        "status: {}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    )
}

#[cfg(test)]
mod driver_guard_tests {
    //! The driver-unavailable predicate, against the string CI printed.

    use super::driver_unavailable_in;

    #[test]
    fn the_cargo_refusal_from_the_trunk_lane_is_recognized() {
        // Verbatim from the coverage-upload job of run 47349518957.
        let log = "Building driver for toolchain `nightly-2026-05-28`\n\
error: no matching package named `dylint_driver` found\n\
location searched: crates.io index\n";
        assert!(
            driver_unavailable_in(log),
            "the offline driver failure must be recognized, or the trunk lane \
             reports it as a lint failure"
        );
    }

    #[test]
    fn a_missing_driver_archive_is_recognized() {
        let log = "error: failed to download `dylint_driver v6.3.0`\n\
note: offline mode (via `--offline`)\n";
        assert!(
            driver_unavailable_in(log),
            "an uncached driver archive is the same precondition as a missing \
             index entry"
        );
    }

    #[test]
    fn a_lint_failure_is_not_mistaken_for_a_missing_driver() {
        let log = "error: use of deprecated function\nmake: *** [Makefile:191: \
lint-whitaker] Error 1\n";
        assert!(
            !driver_unavailable_in(log),
            "a real lint failure must stay a failure"
        );
    }
}
