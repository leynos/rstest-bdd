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
fn only_the_exact_preparation_marker_activates_the_hook() {
    let value = |text: &str| Some(std::ffi::OsString::from(text));
    assert!(
        is_activation_value(value("1").as_deref()),
        "the exact value `1` must activate preparation"
    );
    for other in ["", "0", "true", "yes", " 1", "1 "] {
        assert!(
            !is_activation_value(value(other).as_deref()),
            "only the exact value `1` may activate preparation, got {other:?}"
        );
    }
    assert!(
        !is_activation_value(None),
        "an absent marker must leave preparation inactive"
    );
}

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
    let fixture = Fixture::new().expect("a fixture manifest");
    let invocation = Invocation {
        fixture: &fixture,
        preparation: &preparation,
        step: "spent-deadline",
    };
    let error = cargo_within(
        &invocation,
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
        (PREPARATION_MARKER.into(), "1".into()),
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
fn the_key_inputs_list_named_files_and_cargo_configuration_never_the_record() {
    let inputs = super::key::harness_inputs().expect("the key inputs must resolve");
    let workspace = super::key::workspace_root();
    let scratch = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let record = super::record_path();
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
        inputs.iter().all(|path| path != &record),
        "the published record must never be a named input: {inputs:?}"
    );
    // Cargo configuration beneath the fixture scratch ancestry is deliberately
    // a named input, so the scratch root may contribute `.cargo/config.toml`
    // and nothing else; build output there is excluded by path instead.
    let scratch_inputs: Vec<&PathBuf> = inputs
        .iter()
        .filter(|path| path.starts_with(scratch))
        .collect();
    assert!(
        scratch_inputs.iter().all(|path| {
            path.parent()
                .and_then(Path::file_name)
                .is_some_and(|name| name == ".cargo")
                && path
                    .file_name()
                    .is_some_and(|name| name == "config.toml" || name == "config")
        }),
        "only the scratch Cargo configuration may sit beneath the scratch root as a named \
         input, got {scratch_inputs:?}"
    );
}

/// A custom target tree under a hashed source root never invalidates the key.
///
/// This mirrors the record-key layout: a source tree is a named input and the
/// resolved target root, carrying Cargo's cache tag, the scratch area and the
/// published record, sits beneath it. Publishing the record and writing build
/// output must leave the hash unchanged; editing a real source file must
/// change it.
#[test]
fn a_custom_target_tree_under_a_hashed_source_root_never_changes_the_key() -> io::Result<()> {
    let workspace = tempfile::tempdir()?;
    let source = workspace.path().join("src");
    let target = source.join("build-artefacts");
    let scratch = target.join("tmp");
    std::fs::create_dir_all(&source)?;
    std::fs::create_dir_all(&target)?;
    std::fs::create_dir_all(&scratch)?;
    std::fs::write(source.join("lib.rs"), "pub fn a() {}")?;
    std::fs::write(
        target.join("CACHEDIR.TAG"),
        "Signature: 8a477f597d28d172789f06886806bc55\n",
    )?;
    let roots = vec![source.clone()];
    let before = rstest_bdd_harness::nested_cargo::input_hash(&roots)?;
    std::fs::write(scratch.join(".variant-admission-record.json"), "{}")?;
    std::fs::create_dir_all(target.join("debug/deps"))?;
    std::fs::write(target.join("debug/deps/lib.rlib"), "binary")?;
    let after = rstest_bdd_harness::nested_cargo::input_hash(&roots)?;
    assert_eq!(
        before, after,
        "publishing the record and build output beneath a hashed source must not change the key"
    );
    std::fs::write(source.join("lib.rs"), "pub fn b() {}")?;
    let edited = rstest_bdd_harness::nested_cargo::input_hash(&roots)?;
    assert_ne!(
        before, edited,
        "a genuine source edit must still change the key"
    );
    Ok(())
}

#[test]
fn the_fixture_command_runs_in_the_directory_the_key_resolves_from() {
    let fixture = Fixture::new().expect("a fixture crate");
    let preparation = fixture
        .preparation("variant-a", "feature-a")
        .expect("a preparation");
    let command = fixture_command(&fixture, &preparation, &["build", "--offline"]);
    assert_eq!(
        command.get_current_dir(),
        Some(scratch_root().as_path()),
        "the fixture Cargo command must run in the scratch root the key resolves \
         CARGO_HOME and configuration from"
    );
    let arguments: Vec<String> = command
        .get_args()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    let manifest = fixture.manifest_path();
    let manifest_flag = arguments
        .iter()
        .any(|argument| argument == "--manifest-path");
    let manifest_named = arguments.iter().any(|argument| argument == &manifest);
    assert!(
        manifest_flag && manifest_named,
        "the command must name the fixture manifest: {arguments:?}"
    );
    let probe = super::key::probe_preparation(
        &scratch_root(),
        env_for_directory(&fixture.target, ProfileDestination::ChildScratch)
            .expect("probe environment"),
    )
    .expect("a probe preparation");
    assert_eq!(
        probe.working_directory, preparation.working_directory,
        "the key's compiler probe and Cargo configuration walk must start in the \
         fixture commands' working directory"
    );
}
