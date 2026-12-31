//! Guard behaviour that needs no compile and waits no clock.
//!
//! A zero-length `Deadline` is spent by construction, and an unspawnable
//! program would surface a spawn error if the guard were bypassed, so the
//! `TimedOut` result proves the guard refuses before spawning.

use std::time::Duration;

use rstest_bdd_harness::nested_cargo::{
    Deadline,
    Directories,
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
