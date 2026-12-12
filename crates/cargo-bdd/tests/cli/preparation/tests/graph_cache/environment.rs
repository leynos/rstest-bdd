//! Key coverage for the build environment, toolchain and specifications.
//!
//! The key has to name everything that can change the graph without changing
//! a fixture file: a build flag, the compiler `rustup` resolves, and the
//! contents of a target specification a Cargo configuration names. Each case
//! drives `record_key` with the variable or file in place.

use std::{ffi::OsString, time::Duration};

use cap_std::{ambient_authority, fs_utf8::Dir};
use rstest::rstest;
use rstest_bdd_harness::nested_cargo;

use super::{
    super::{
        record::{
            ConfiguredTarget,
            configuration_specifications,
            effective_target,
            specification_hashes,
            specification_hashes_of,
            toolchain_identity,
        },
        record_key,
    },
    fixture_root,
    inputs_with_target,
    inputs_with_vars,
    scratch,
};

/// A deadline generous enough for the identity probes in these cases.
fn key_deadline() -> nested_cargo::Deadline {
    nested_cargo::Deadline::starting_now(Duration::from_secs(300))
}

#[rstest]
fn the_record_key_covers_the_build_environment() -> eyre::Result<()> {
    // A flag can change the resolved target's cfg set, and so the closure,
    // without changing a fixture file. The build stamp fingerprints the same
    // variables; if the key ignored them, a stamp for the new flags could be
    // paired with a declaration resolved under the old ones.
    let base = record_key(&inputs_with_target(None)?)?;
    let flags = record_key(&inputs_with_vars(vec![(
        OsString::from("RUSTFLAGS"),
        OsString::from("--cfg custom"),
    )])?)?;

    assert_ne!(
        base, flags,
        "the record key must change when a build-relevant variable changes"
    );
    Ok(())
}

#[rstest]
fn the_record_key_ignores_the_runner_identity() -> eyre::Result<()> {
    // The preparation pass and the timed pass are separate nextest runs, and
    // every variable in this family differs between them. Hashing any of them
    // would make each prepared record a miss for the readers it was written
    // for.
    let first = record_key(&inputs_with_vars(vec![(
        OsString::from("NEXTEST_RUN_ID"),
        OsString::from("preparation-pass"),
    )])?)?;
    let second = record_key(&inputs_with_vars(vec![(
        OsString::from("NEXTEST_RUN_ID"),
        OsString::from("timed-pass"),
    )])?)?;

    assert_eq!(
        first, second,
        "the record key must not depend on which nextest run produced it"
    );
    Ok(())
}

#[rstest]
fn the_record_key_includes_the_effective_specifications(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // The helper is tested directly below; this case pins its wiring into the
    // key. A key that composed the environment but dropped the effective
    // specification hashes would admit a record after an in-place edit.
    let scratch = scratch?;
    let specification = scratch.path().join("spec.json");
    std::fs::write(
        &specification,
        br#"{"llvm-target":"x86_64-unknown-linux-gnu"}"#,
    )?;
    let specification = specification.to_string_lossy();
    let inputs = inputs_with_target(Some(&specification))?;
    let configured = effective_target(&inputs.0)?;
    let hashes = specification_hashes_of(
        &inputs.0,
        configured
            .as_ref()
            .map_or(&[][..], ConfiguredTarget::values),
    )?;
    let key = record_key(&inputs)?;

    assert!(
        !hashes.is_empty() && key.contains(&hashes),
        "the key must carry the effective specification hashes {hashes:?}: {key}"
    );
    Ok(())
}

#[rstest]
fn configuration_discovery_walks_the_fixture_working_directory(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // Cargo climbs from the command's working directory, so a configuration
    // between the workspace and the fixture applies to the graph. Discovery
    // must start at that directory, not only at the workspace root, or an
    // external child configuration could change the graph without changing a
    // hashed input.
    let scratch = scratch?;
    let root = fixture_root(&scratch)?;
    let working = root.join("fixture");
    Dir::create_ambient_dir_all(&working, ambient_authority())?;
    let directory = Dir::open_ambient_dir(&working, ambient_authority())?;
    directory.create_dir_all(".cargo")?;
    directory.write(".cargo/config.toml", b"[build]\ntarget = \"spec.json\"\n")?;
    directory.write(
        "spec.json",
        br#"{"llvm-target":"x86_64-unknown-linux-gnu"}"#,
    )?;

    // Compare the discovery with and without the fixture working directory.
    // Comparing against a separately hashed path would depend on how each
    // platform spells the same file (Windows may add an extended-length
    // prefix), so the difference the walk itself makes is the evidence.
    let environment = inputs_with_target(None)?.0;
    let outside =
        configuration_specifications(&environment, root.as_std_path(), root.as_std_path())?;
    let inside =
        configuration_specifications(&environment, root.as_std_path(), working.as_std_path())?;

    assert_ne!(
        outside, inside,
        "a specification named by the working directory's configuration must be hashed; \
         the root walk returned {outside} and the fixture walk returned {inside}"
    );
    Ok(())
}

#[rstest]
fn the_record_key_names_the_resolved_toolchain() -> eyre::Result<()> {
    // A `rustup` default change or a compiler replaced at a fixed path sets no
    // build variable. The key therefore carries the Cargo and compiler
    // identities the fixture build resolves, so such a change cannot admit a
    // graph resolved by the earlier pair.
    let inputs = inputs_with_target(None)?;
    let identity = toolchain_identity(&inputs.0, key_deadline())?;
    let key = record_key(&inputs)?;

    assert!(
        key.contains(&identity),
        "the key must name the toolchain identity {identity:?}: {key}"
    );
    Ok(())
}

#[rstest]
fn a_configuration_named_target_specification_is_hashed_by_content(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // `build.target` can name a specification file instead of a triple. The
    // configuration file is hashed as a family input, but editing the file it
    // names changes the graph without changing the configuration, so the
    // specification's contents must reach the key too.
    let scratch = scratch?;
    let directory = Dir::open_ambient_dir(fixture_root(&scratch)?, ambient_authority())?;
    directory.create_dir_all(".cargo")?;
    directory.write(".cargo/config.toml", b"[build]\ntarget = \"spec.json\"\n")?;
    directory.write(
        "spec.json",
        br#"{"llvm-target":"x86_64-unknown-linux-gnu"}"#,
    )?;
    let config = fixture_root(&scratch)?
        .join(".cargo/config.toml")
        .into_std_path_buf();
    let environment = inputs_with_target(None)?.0;
    let first = specification_hashes(&environment, std::slice::from_ref(&config))?;

    directory.write(
        "spec.json",
        br#"{"llvm-target":"aarch64-unknown-linux-gnu"}"#,
    )?;
    let second = specification_hashes(&environment, std::slice::from_ref(&config))?;

    assert_ne!(
        first, second,
        "the key must change when a configuration-named specification's contents change"
    );
    Ok(())
}

#[rstest]
fn the_record_key_covers_the_target_lookup_path() -> eyre::Result<()> {
    let base = record_key(&inputs_with_vars(vec![])?)?;
    let moved = record_key(&inputs_with_vars(vec![(
        OsString::from("RUST_TARGET_PATH"),
        OsString::from("/elsewhere"),
    )])?)?;
    assert_ne!(
        base, moved,
        "a changed custom-target lookup directory must change the key"
    );
    Ok(())
}
