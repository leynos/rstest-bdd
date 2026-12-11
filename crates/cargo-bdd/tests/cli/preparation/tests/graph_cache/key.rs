//! The record's admission key, and the environment the live queries receive.
//!
//! The key must change whenever the graph the queries would resolve changes:
//! for a target selection, and for the contents of a target-specification file
//! whose path stays the same. The metadata command's environment is asserted
//! rather than spawned, because the environment is the question.

use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    path::Path,
};

use cap_std::{ambient_authority, fs_utf8::Dir};
use proptest::prelude::*;
use rstest::rstest;
use rstest_bdd_harness::nested_cargo;

use super::{
    super::{
        live::{metadata_command, resolve_live},
        record::{HOST_ENV, KeyParts, compose_key, ensure_key_stable_with},
        record_key,
    },
    fixture_root,
    inputs_with_target,
    scratch,
};
use crate::preparation::budget::Budget;

#[rstest]
fn the_record_key_covers_the_target_selection() -> eyre::Result<()> {
    // `cargo tree` filters the graph by the host's target unless
    // `CARGO_BUILD_TARGET` names another, so two selections can resolve
    // different closures from the same files. The build stamp records that
    // variable, and the graph key must agree: a target change that reused the
    // old record would leave the new target's packages outside the
    // declaration, and their eviction would pass the gate.
    let host = record_key(&inputs_with_target(None)?)?;
    let selected = record_key(&inputs_with_target(Some("x86_64-unknown-linux-gnu"))?)?;

    assert_ne!(
        host, selected,
        "the record key must change when the target selection changes"
    );
    Ok(())
}

#[rstest]
fn the_record_key_names_the_host_identity() -> eyre::Result<()> {
    // With no target selected, `cargo tree` filters by the host. A target
    // root reused under another host architecture must not admit the earlier
    // host's closure, so the host is part of the key even when the target
    // variable is unset.
    let key = record_key(&inputs_with_target(None)?)?;
    let host = format!(
        "{}/{}/{HOST_ENV}",
        std::env::consts::OS,
        std::env::consts::ARCH
    );

    assert!(
        key.contains(&format!("host={host}")),
        "the key must name the host identity {host}: {key}"
    );
    Ok(())
}

#[rstest]
fn a_changed_source_digest_refuses_publication() -> eyre::Result<()> {
    // The graph queries run after the caller hashed the family roots. An edit
    // in that window would let the resolved graph be stored under the older
    // digest, and a later return to the older inputs would then admit the
    // newer graph. The guard rehashes the roots before publication; the
    // digest is injected here because a test may not edit the checkout's real
    // manifests.
    let inputs = inputs_with_target(None)?;
    let current = record_key(&inputs)?;
    ensure_key_stable_with(&current, &inputs, || Ok(inputs.2.clone()))?;

    let error = ensure_key_stable_with(&current, &inputs, || {
        Ok("a-digest-from-after-an-edit".to_owned())
    })
    .expect_err("a changed source digest must refuse publication");
    let text = format!("{error:#}");
    assert!(
        text.contains("changed while their graph was being resolved"),
        "the refusal must name the race: {text}"
    );
    assert!(
        text.contains("make prepare-nested-fixtures"),
        "the refusal must name the remedy: {text}"
    );
    Ok(())
}

#[rstest]
fn a_key_changed_during_resolution_is_refused() -> eyre::Result<()> {
    // The source digest can match while the rest of the key changed: a target
    // specification's contents are hashed into the key but not into the
    // family roots. This branch pins that comparison.
    let inputs = inputs_with_target(None)?;
    let current = record_key(&inputs)?;
    ensure_key_stable_with(&current, &inputs, || Ok(inputs.2.clone()))?;

    let error = ensure_key_stable_with("a-key-from-before-an-edit", &inputs, || {
        Ok(inputs.2.clone())
    })
    .expect_err("a changed key must refuse publication");
    let text = format!("{error:#}");
    assert!(
        text.contains("changed while their graph was being resolved"),
        "the refusal must name the race: {text}"
    );
    Ok(())
}

#[rstest]
fn the_record_key_covers_a_target_specification_edit(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // A path-valued `CARGO_BUILD_TARGET` names a specification file, and
    // Cargo resolves it against the fixture directory. Editing that file
    // changes the graph without changing its path, so the key must cover the
    // file's contents as well as the selection's spelling.
    let scratch = scratch?;
    let directory = Dir::open_ambient_dir(fixture_root(&scratch)?, ambient_authority())?;
    directory.write(
        "target.json",
        br#"{"llvm-target":"x86_64-unknown-linux-gnu"}"#,
    )?;
    let specification = fixture_root(&scratch)?.join("target.json");
    let first = record_key(&inputs_with_target(Some(specification.as_str()))?)?;

    directory.write(
        "target.json",
        br#"{"llvm-target":"aarch64-unknown-linux-gnu"}"#,
    )?;
    let second = record_key(&inputs_with_target(Some(specification.as_str()))?)?;

    assert_ne!(
        first, second,
        "the record key must change when a target specification's contents change"
    );
    Ok(())
}

#[rstest]
fn the_metadata_command_carries_the_fixture_environment(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // The query must resolve the graph the fixture build resolves, so it runs
    // in the build's filtered environment rather than this process's. The
    // command is asserted rather than spawned: the environment it would
    // receive is exactly the question, and no Cargo is needed to answer it.
    let scratch = scratch?;
    let target = scratch.path().join("target");
    let environment = nested_cargo::env_from_vars(
        vec![
            (
                OsString::from("CARGO_HOME"),
                scratch.path().as_os_str().to_owned(),
            ),
            (
                OsString::from("CARGO_MAKEFLAGS"),
                OsString::from("stale-jobserver"),
            ),
        ],
        Some(&target),
        nested_cargo::ProfileDestination::Caller,
    )?;
    let command = metadata_command(&environment, Path::new("/fixture"));

    assert_eq!(
        command.get_program(),
        OsStr::new(env!("CARGO")),
        "the query must run the Cargo the fixture build runs"
    );
    let variables: BTreeMap<OsString, Option<OsString>> = command
        .get_envs()
        .map(|(key, value)| (key.to_owned(), value.map(OsStr::to_owned)))
        .collect();
    assert_eq!(
        variables.get(OsStr::new("CARGO_HOME")),
        Some(&Some(scratch.path().as_os_str().to_owned())),
        "the fixture's Cargo home must reach the query"
    );
    assert!(
        !variables.contains_key(OsStr::new("CARGO_MAKEFLAGS")),
        "the outer jobserver must be stripped before the query starts"
    );
    assert_eq!(
        variables.get(OsStr::new("CARGO_TARGET_DIR")),
        Some(&Some(target.as_os_str().to_owned())),
        "the query must see the same target root as the fixture build"
    );

    let arguments: Vec<&OsStr> = command.get_args().collect();
    for expected in [
        OsStr::new("metadata"),
        OsStr::new("--locked"),
        OsStr::new("--offline"),
        OsStr::new("--manifest-path"),
    ] {
        assert!(
            arguments.contains(&expected),
            "the query arguments must contain {expected:?}: {arguments:?}"
        );
    }
    let manifest = Path::new("/fixture").join("Cargo.toml");
    assert!(
        arguments
            .iter()
            .any(|argument| Path::new(*argument) == manifest),
        "the query must name the fixture manifest: {arguments:?}"
    );
    Ok(())
}

#[rstest]
fn a_spent_budget_refuses_before_the_closure_query_starts() -> eyre::Result<()> {
    // The cap that spends the timed gate's budget lives in `resolve_live`, not
    // in a test-supplied acquisition. A zero deadline must refuse before Cargo
    // is started, and the refusal must name the query it declined to run.
    let inputs = inputs_with_target(None)?;
    let budget = Budget {
        deadline: nested_cargo::Deadline::starting_now(std::time::Duration::ZERO),
        query_limit: super::super::super::closure::TIMED_GRAPH_QUERY_TIMEOUT,
    };
    let error = resolve_live(&inputs.0, budget).expect_err("a spent budget must refuse");
    let text = format!("{error:#}");

    assert!(
        text.contains("fixture dependency closure"),
        "the refusal must name the command it declined to start: {text}"
    );
    assert!(
        !text.contains("cargo tree"),
        "a spent budget must not report the query as having run and failed: {text}"
    );
    Ok(())
}

/// Compose a key for a fixed host, so a property case reads as its parts.
fn composed(inputs: &str, target: &str, environment: &str, specification: Option<&str>) -> String {
    compose_key(KeyParts {
        inputs,
        target,
        host: "linux/x86_64/gnu",
        environment,
        specification,
    })
}

proptest! {
    /// Distinct source digests must never compose the same key.
    #[test]
    fn distinct_source_digests_never_share_a_key(
        first in "[0-9a-f]{0,16}",
        second in "[0-9a-f]{0,16}",
    ) {
        prop_assume!(first != second);
        prop_assert_ne!(
            composed(&first, "host", "env", None),
            composed(&second, "host", "env", None)
        );
    }

    /// A separator in a value must not be able to forge another value's key.
    #[test]
    fn distinct_target_selections_never_share_a_key(
        first in ".{0,32}",
        second in ".{0,32}",
    ) {
        prop_assume!(first != second);
        prop_assert_ne!(
            composed("inputs", &first, "env", None),
            composed("inputs", &second, "env", None)
        );
    }

    /// Distinct specification hashes must never compose the same key.
    #[test]
    fn distinct_specifications_never_share_a_key(
        first in ".{0,32}",
        second in ".{0,32}",
    ) {
        prop_assume!(first != second);
        prop_assert_ne!(
            composed("inputs", "host", "env", Some(&first)),
            composed("inputs", "host", "env", Some(&second))
        );
    }

    /// A specification must always change the key, and its absence is distinct.
    #[test]
    fn a_specification_always_changes_the_key(specification in ".{0,32}") {
        prop_assert_ne!(
            composed("inputs", "host", "env", None),
            composed("inputs", "host", "env", Some(&specification))
        );
    }

    /// Distinct build environments must never compose the same key.
    #[test]
    fn distinct_environments_never_share_a_key(
        first in ".{0,32}",
        second in ".{0,32}",
    ) {
        prop_assume!(first != second);
        prop_assert_ne!(
            composed("inputs", "host", &first, None),
            composed("inputs", "host", &second, None)
        );
    }
}
