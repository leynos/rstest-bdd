//! `-vV` probes whose stdout does not finish are refused rather than parsed.
//!
//! The probe parses a complete version report; a prefix that contains all
//! three identity fields is still not a complete report. One shim keeps a
//! descendant holding the inherited stdout write end so the probe's own output
//! reaches EOF only after the collection deadline; another exits non-zero
//! after printing a partial report. Both tests assert that the refused error
//! names the incomplete stream and the retained bytes.

use std::{fs, io, time::Duration};

use super::super::{Scene, identity_with};
use crate::nested_cargo::{
    ProfileDestination,
    env_from_vars,
    preparation::test_shims::write_script,
};

#[test]
fn an_unfinished_verbose_probe_is_refused_before_parsing() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    let root = fs::canonicalize(directory.path())?;
    let cargo = root.join("cargo");
    // The direct child reports the full identity, then leaves a descendant
    // holding stdout open. Collection therefore ends at the shared deadline
    // with a retained prefix that still contains every identity line.
    write_script(
        &cargo,
        concat!(
            "printf 'release: 1.0\\ncommit-hash: abc\\nhost: host\\n'; ",
            "sleep 30 &"
        ),
    )?;
    let environment = env_from_vars(
        vec![(
            "CARGO_HOME".into(),
            root.join("cargo-home").into_os_string(),
        )],
        Some(&root.join("target")),
        ProfileDestination::Caller,
    )?;
    let scene = Scene {
        environment: &environment,
        working_directory: &root,
    };

    let started = std::time::Instant::now();
    let error = identity_with(&cargo, &scene, None)
        .expect_err("an unfinished `-vV` stdout must not be parsed as the whole report");
    assert_eq!(
        error.kind(),
        io::ErrorKind::InvalidData,
        "an incomplete stream is a data refusal, not a timeout: {error}"
    );
    let text = error.to_string();
    assert!(
        text.contains("did not produce a complete stdout"),
        "the refusal must name the incomplete stream: {text}"
    );
    assert!(
        text.contains("stopped at collection deadline"),
        "the refusal must name the terminal reason: {text}"
    );
    assert!(
        text.contains("release: 1.0"),
        "both prefixes must remain in the diagnostic: {text}"
    );
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "the probe must return at the collection grace deadline, not the descendant's lifetime"
    );
    Ok(())
}

#[test]
fn a_failed_probe_with_incomplete_stdout_is_refused_for_incompleteness() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    let root = fs::canonicalize(directory.path())?;
    let cargo = root.join("cargo");
    // The direct child fails immediately after printing a partial identity
    // while a descendant keeps stdout open, so both a failed exit and an
    // incomplete stream are true. The refusal must still be the completeness
    // gate, not a parse of the prefix.
    write_script(&cargo, "printf 'release: 1.0\\n'; sleep 30 & exit 1")?;
    let environment = env_from_vars(
        vec![(
            "CARGO_HOME".into(),
            root.join("cargo-home").into_os_string(),
        )],
        Some(&root.join("target")),
        ProfileDestination::Caller,
    )?;
    let scene = Scene {
        environment: &environment,
        working_directory: &root,
    };
    let error = identity_with(&cargo, &scene, None)
        .expect_err("a failed probe with incomplete stdout must be refused");
    assert_eq!(
        error.kind(),
        io::ErrorKind::InvalidData,
        "a failed incomplete probe is a data refusal: {error}"
    );
    let text = error.to_string();
    assert!(
        text.contains("did not produce a complete stdout"),
        "the refusal must name the incomplete stream: {text}"
    );
    Ok(())
}
