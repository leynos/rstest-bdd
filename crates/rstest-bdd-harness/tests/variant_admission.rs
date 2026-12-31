//! End-to-end admission across two feature variants sharing one Cargo profile.
//!
//! The artefact gate requires the exact names a stamp recorded, so the premise
//! that removal of the old hash-substitution rule rests on is a property of
//! Cargo rather than of this crate: rebuilding an unchanged request must
//! reproduce the same metadata hash. The `nested_fixture_preparation` test
//! builds one tiny fixture crate twice, with different feature selections, into
//! one temporary target directory, so both variants coexist. It then evicts only
//! the first variant's hashed unit and checks that the survivor's files remain
//! while the first family's stamp refuses, and that rebuilding the first
//! request with no change reproduces its recorded paths. A second experiment
//! runs `cargo clean -p` before rebuilding to prove the same hash stability in
//! a clean target.
//!
//! Every compile — both deliberate rebuilds included — happens in the
//! preparation hook. The two named regression cases read the record that hook
//! publishes and assert the same observations against it; they never create a
//! fixture, clean a package, or build one, and a missing or stale record fails
//! with the focused `make prepare-nested-fixtures` command under either runner.
//!
//! Unix-only: nested `cargo` from tests is unreliable on Windows under
//! nextest, the same reason the sibling helper suites are gated.

#![cfg(unix)]

#[path = "variant_admission/command.rs"]
mod command;
#[path = "variant_admission/experiment.rs"]
mod experiment;
#[path = "variant_admission/record.rs"]
mod record;
#[path = "variant_admission/stamp.rs"]
mod stamp;
#[path = "variant_admission/support.rs"]
mod support;

use std::io;

use record::Observed;
use support::{describe_key, experiment_window, reader_deadline, record_path};

/// Read the current record without creating a fixture or starting a build.
fn current_record() -> Observed {
    let key = match describe_key(reader_deadline()) {
        Ok(key) => key,
        Err(error) => panic!("the record key could not be computed: {error}"),
    };
    match record::load(&record_path(), &key) {
        Ok(observed) => observed,
        Err(miss) => panic!("{}", miss.describe()),
    }
}

/// A surviving variant must not satisfy the stamp for an evicted one.
///
/// Two families build different feature selections into one profile with the
/// same ownership list. Preparing A before B keeps B out of A's stamp and puts
/// both hashes in B's. A's stamp must stay byte-identical across B's
/// preparation, and its recorded names must not contain B's hash. Evicting only
/// A's hashed paths then leaves B's files in place while A's unchanged inputs
/// no longer match the tree. Rebuilding A with the identical command must
/// restore the recorded paths and admission without a new stamp.
#[test]
fn two_feature_variants_in_one_profile_admit_only_the_recorded_request() {
    let observed = current_record();
    let variants = &observed.variants;
    assert!(
        variants.first_build_units > 0,
        "the first preparation must have compiled the fixture"
    );
    assert!(
        variants.first_admitted,
        "a just-prepared family must be reusable"
    );
    assert!(
        variants.stamp_unchanged,
        "the sibling's preparation must not rewrite the first family's stamp"
    );
    assert!(
        variants.first_admitted_after_sibling,
        "both variants coexist, so the first family's files are still present"
    );
    assert!(
        variants.second_added_one_hash,
        "the second build must add exactly one different metadata hash"
    );
    assert!(
        variants.evicted_admission_refused,
        "a different feature selection must not answer for the evicted variant"
    );
    assert!(
        !variants.evicted_missing.is_empty(),
        "the evicted variant must leave missing paths"
    );
    assert_eq!(
        variants.evicted_missing, variants.expected_missing,
        "only the first variant's hashed paths may be missing"
    );
    assert!(
        !variants.expected_survivors.is_empty(),
        "the second variant must record hashed files that can survive"
    );
    assert_eq!(
        variants.evicted_survivors,
        Vec::<String>::new(),
        "every one of the sibling's hashed files must survive the selective eviction"
    );
    assert_eq!(
        variants.nextest_refusal_kind, "NotFound",
        "the Nextest gate must refuse an evicted stamp"
    );
    assert!(
        !variants.nextest_refusal_callback_invoked,
        "the Nextest gate must refuse without invoking its build callback"
    );
    assert!(
        variants.nextest_refusal_names_missing,
        "the refusal must name the missing path"
    );
    assert!(
        variants.rebuild_units > 0,
        "the unchanged request must be recompiled, not reused"
    );
    assert!(
        variants.restored_paths,
        "the unchanged request must restore every recorded path"
    );
    assert!(
        variants.restored_admission,
        "an unchanged request reproduces the names its stamp recorded"
    );
}

/// An unchanged request rebuilds under its original paths in a clean target.
///
/// `cargo clean -p` removes every variant of the package, so this control uses
/// its own disposable target. The stamp is withdrawn before the comparison so
/// preparation records the tree Cargo has just rebuilt; comparing that record
/// with the original is what proves the hash and the output names are stable
/// for an unchanged request.
#[test]
fn an_unchanged_request_reproduces_its_recorded_paths() {
    let observed = current_record();
    let rebuild = &observed.rebuild;
    assert!(
        !rebuild.before_paths.is_empty(),
        "the first preparation must record paths the stamp vouches for"
    );
    assert!(
        rebuild.initial_admission,
        "a just-prepared family must be reusable"
    );
    assert!(
        rebuild.rebuild_units > 0,
        "the cleaned package must be recompiled"
    );
    assert_eq!(
        rebuild.after_paths, rebuild.before_paths,
        "an unchanged request must reproduce its recorded paths"
    );
    assert!(
        rebuild.restored_admission,
        "the restored tree must be reusable against the original request"
    );
}

/// Build both scratch fixtures and publish what the real Cargo experiments
/// observed.
///
/// Every compile these tests depend on happens here, including the two
/// deliberate rebuilds that are the behaviour under test. The timed assertions
/// read the published record, so a deep compile queue cannot spend their time.
/// `.config/nextest.toml` runs this test first with the preparation budget, and
/// `make prepare-nested-fixtures` selects it.
#[test]
fn nested_fixture_preparation() -> io::Result<()> {
    let deadline = experiment_window();
    let path = record_path();
    // `record::prepare` removes any previous record before the key probe runs,
    // so a failure or interruption during the probe, the experiments or
    // publication leaves no current record. A current record is written back
    // unchanged and the experiments do not run.
    let prepared = record::prepare(
        &path,
        || describe_key(deadline),
        || experiment::run_both(deadline),
    )?;
    tracing::info!(
        record = %path.display(),
        reused = prepared.reused,
        variant_rows = prepared.observed.variants.rebuild_units,
        "variant_admission: preparation finished"
    );
    Ok(())
}
