//! Execute the published mutable-world fence through the ordinary test harness.
//!
//! This uses the existing locked rebuild fixture and its bounded child process.
//! The extracted source has no injected helpers or rewritten macro invocation.
//! Its final count assertion proves that the documented steps executed. A
//! second run changes only the feature's expectation and must fail in `Then`.

use cap_std::{ambient_authority, fs::Dir};
use eyre::Result;
use serial_test::serial;

use super::{fixtures, process};
use crate::documentation_examples::documented_example;

#[test]
#[serial]
fn published_scenario_fence_executes_and_rejects_wrong_expectation() -> Result<()> {
    let example = documented_example("mutable-world-scenario")?;
    assert_eq!(example.language.as_str(), "rust,no_run");
    fixtures::ensure_documented_fixture_copied();
    let source = Dir::open_ambient_dir(env!("CARGO_MANIFEST_DIR"), ambient_authority())?;
    let scratch = Dir::open_ambient_dir(fixtures::scratch_documented_dir(), ambient_authority())?;
    let feature = source.read_to_string("tests/features/mutable_world.feature")?;
    scratch.write("tests/published_scenario.rs", &example.body)?;
    scratch.write("tests/features/mutable_world.feature", &feature)?;

    let child_env = process::build_child_env();
    let args = [
        "test",
        "--locked",
        "--offline",
        "--test",
        "published_scenario",
        "--",
        "--exact",
        "mutable_world",
        "--nocapture",
    ];
    let mut command = process::cargo_command(&child_env, &fixtures::scratch_documented_dir());
    command.args(args);
    let baseline = process::Captured::from(process::run_bounded(&mut command)?);
    assert!(
        baseline.status,
        "published fence failed\n{}",
        baseline.stdout
    );
    assert!(
        baseline.stdout.contains("test mutable_world ... ok")
            && baseline.stdout.contains("1 passed"),
        "the generated scenario must execute its count assertion\n{}",
        baseline.stdout
    );

    let wrong = feature.replace("Then the world equals 3", "Then the world equals 4");
    assert_ne!(
        feature, wrong,
        "negative control must change the expectation"
    );
    scratch.write("tests/features/mutable_world.feature", wrong)?;
    let negative = process::run_bounded(&mut command);
    scratch.write("tests/features/mutable_world.feature", feature)?;
    let negative = process::Captured::from(negative?);
    assert!(
        !negative.status
            && negative.stdout.contains("the world equals 4")
            && negative.stdout.contains("right: 4"),
        "the documented Then step must reject the wrong expectation\n{}",
        negative.stdout
    );
    Ok(())
}
