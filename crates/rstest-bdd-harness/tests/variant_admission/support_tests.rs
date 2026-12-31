//! Guard behaviour that needs no compile and waits no clock.
//!
//! A zero-length `Deadline` is spent by construction. The refusal must carry
//! the deadline guard's own message, which only `Deadline::cap` produces; a
//! timeout from a spawned child would not name the expired preparation
//! deadline, so the message check proves the guard refuses before spawning.

use std::time::Duration;

use proptest::prelude::*;
use rstest_bdd_harness::nested_cargo::{
    Deadline,
    Directories,
    PREPARATION_COMMAND_TIMEOUT,
    Preparation,
    ProfileDestination,
    Sources,
    env_for_directory,
};

use super::*;

#[test]
fn a_spent_deadline_refuses_before_spawning_cargo() {
    let fixture_dir = tempfile::tempdir().expect("a temp directory");
    let environment = env_for_directory(fixture_dir.path(), ProfileDestination::ChildScratch)
        .expect("environment");
    let preparation = Preparation::new(
        Sources::new("variant-a", "feature-a", INPUTS),
        Directories::new(fixture_dir.path(), fixture_dir.path()),
        environment,
    )
    .expect("preparation");
    let error = cargo_within(
        &preparation,
        "spent-deadline",
        &["build", "--offline"],
        Deadline::starting_now(Duration::ZERO),
    )
    .expect_err("a spent deadline must refuse");
    assert_eq!(
        error.kind(),
        std::io::ErrorKind::TimedOut,
        "an exhausted budget must report a timeout, not a spawn failure: {error}"
    );
    let message = error.to_string();
    assert!(
        message.contains("preparation deadline expired before"),
        "the refusal must be the deadline guard's own message, not a child \
         timeout; got: {message}"
    );
}

#[test]
fn build_settings_exclude_runner_only_variables_and_keep_build_ones() {
    let vars = vec![
        ("RUSTFLAGS".into(), "-D warnings".into()),
        ("NEXTEST_RUN_ID".into(), "run-1".into()),
        ("LLVM_PROFILE_FILE".into(), "a.profraw".into()),
        ("CARGO_TARGET_TMPDIR".into(), "/tmp/scratch".into()),
    ];
    let environment = rstest_bdd_harness::nested_cargo::env_from_vars(
        vars,
        Some(Path::new("/tmp/variant-admission-fallback")),
        ProfileDestination::ChildScratch,
    )
    .expect("the synthetic fixture environment should resolve");
    assert_eq!(
        build_settings(&environment),
        vec![("RUSTFLAGS".to_owned(), "-D warnings".to_owned())],
        "only build-relevant variables may enter the record key"
    );
}

#[test]
fn a_spent_budget_refuses_any_cargo_attempt_before_spawning() {
    let error = spawn_bound(
        Deadline::starting_now(Duration::ZERO),
        "cargo build --offline",
    )
    .expect_err("a spent budget must refuse");
    assert_eq!(
        error.kind(),
        std::io::ErrorKind::TimedOut,
        "an exhausted budget must report a timeout: {error}"
    );
    assert!(
        error.to_string().contains("cargo build --offline"),
        "the refusal must name the command it declined to start: {error}"
    );
}

#[test]
fn a_failed_command_attempt_is_recorded_at_the_command_boundary() -> io::Result<()> {
    let fixture_dir = tempfile::tempdir()?;
    let report = fixture_dir.path().join("report.txt");
    let captured = CapturedOutput {
        status: false,
        stdout: String::new(),
        stderr: "spawn failed".to_owned(),
    };
    crate::command::record_command_to(
        &report,
        "failed-attempt",
        &["build", "--offline"],
        &captured,
    );
    let text = std::fs::read_to_string(&report)?;
    assert!(
        text.contains("step=failed-attempt verb=build"),
        "a failed attempt must be recorded at the command boundary: {text}"
    );
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn a_spawn_bound_never_exceeds_either_budget(
        remaining_secs in 1u64..(PREPARATION_COMMAND_TIMEOUT.as_secs() * 4),
    ) {
        let remaining = Duration::from_secs(remaining_secs);
        let deadline = Deadline::starting_now(remaining);
        let bound = spawn_bound(deadline, "cargo build")
            .expect("a positive remaining budget must produce a bound");
        prop_assert!(bound <= PREPARATION_COMMAND_TIMEOUT, "bound {bound:?} exceeded the command cap");
        prop_assert!(bound <= remaining, "bound {bound:?} exceeded the remaining budget");
        if remaining_secs > PREPARATION_COMMAND_TIMEOUT.as_secs() + 60 {
            prop_assert_eq!(bound, PREPARATION_COMMAND_TIMEOUT);
        }
    }
}

#[test]
fn the_key_inputs_list_named_files_and_cargo_configuration_never_scratch() {
    let inputs = super::key::harness_inputs().expect("the key inputs must resolve");
    let workspace = super::key::workspace_root();
    let scratch = Path::new(env!("CARGO_TARGET_TMPDIR"));
    assert!(
        inputs
            .iter()
            .any(|path| path == &workspace.join("Cargo.lock")),
        "the lockfile must be a key input: {inputs:?}"
    );
    assert!(
        inputs
            .iter()
            .any(|path| path == &workspace.join("crates/rstest-bdd-harness/src")),
        "the harness source must be a key input: {inputs:?}"
    );
    assert!(
        inputs
            .iter()
            .all(|path| path != scratch && !path.starts_with(scratch)),
        "the scratch root and the record inside it must never be hashed: {inputs:?}"
    );
}
