//! End-to-end admission across two feature variants sharing one Cargo profile.
//!
//! The artefact gate requires the exact names a stamp recorded, so the premise
//! that removal of the old hash-substitution rule rests on is a property of
//! Cargo rather than of this crate: rebuilding an unchanged request must
//! reproduce the same metadata hash. These cases build one tiny fixture crate
//! twice, with different feature selections, into one temporary target
//! directory, so both variants coexist. They then evict only the first
//! variant's hashed unit and check that the survivor's files remain while the
//! first family's stamp refuses, and that rebuilding the first request with no
//! change reproduces its recorded paths.
//!
//! Unix-only: nested `cargo` from tests is unreliable on Windows under
//! nextest, the same reason the sibling helper suites are gated.

#![cfg(unix)]

#[path = "variant_admission/stamp.rs"]
mod stamp;
#[path = "variant_admission/support.rs"]
mod support;

use std::io;

use rstest_bdd_harness::nested_cargo::{Admission, count_compiling, invalidate};
use stamp::{evict_recorded, metadata_hashes, recorded_paths, stamp_bytes};
use support::{FEATURE, Fixture, admission, cargo, clean_package, nextest_refusal, prepare};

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
fn two_feature_variants_in_one_profile_admit_only_the_recorded_request() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let first = fixture.preparation("variant-a", "feature-a")?;
    let second = fixture.preparation("variant-b", "feature-b")?;

    prepare(&first, None)?;
    let first_stamp = stamp_bytes(&first)?;
    let first_recorded = recorded_paths(&first)?;
    let first_hashes = metadata_hashes(&first_recorded);
    assert_eq!(
        first_hashes.len(),
        1,
        "the first build must record exactly its own metadata hash: {first_recorded:?}"
    );
    assert_eq!(
        admission(&first)?,
        Admission::Reusable,
        "a just-prepared family must be reusable"
    );

    prepare(&second, Some(FEATURE))?;
    assert_eq!(
        stamp_bytes(&first)?,
        first_stamp,
        "the sibling's preparation must not rewrite the first family's stamp"
    );
    assert_eq!(
        admission(&first)?,
        Admission::Reusable,
        "both variants coexist, so the first family's files are still present"
    );

    let second_recorded = recorded_paths(&second)?;
    let second_hashes = metadata_hashes(&second_recorded);
    let mut new_hashes = second_hashes.difference(&first_hashes).cloned();
    let second_hash = new_hashes
        .next()
        .expect("the second build must add a different metadata hash");
    assert!(
        new_hashes.next().is_none(),
        "the second build must add exactly one new hash, got {second_hashes:?}"
    );
    assert!(
        first_recorded
            .iter()
            .all(|name| !name.contains(second_hash.as_str())),
        "the second family's hash must be absent from the first family's recorded paths"
    );

    let profile = first
        .artefacts
        .first()
        .cloned()
        .expect("the fixture describes the profile its units land in");
    evict_recorded(&profile, &first_recorded)?;
    for name in second_recorded
        .iter()
        .filter(|name| name.contains(second_hash.as_str()))
    {
        assert!(
            profile.join(name).is_file(),
            "the sibling's file must survive the selective eviction: {name}"
        );
    }

    assert_eq!(
        admission(&first)?,
        Admission::NotPrepared,
        "a different feature selection must not answer for the evicted variant"
    );
    let error = nextest_refusal(&first)?;
    assert_eq!(
        error.kind(),
        io::ErrorKind::NotFound,
        "the Nextest gate must refuse an evicted stamp: {error}"
    );
    let message = error.to_string();
    let missing: Vec<&String> = first_recorded
        .iter()
        .filter(|name| !profile.join(name).exists())
        .collect();
    let expected: Vec<&String> = first_recorded
        .iter()
        .filter(|name| !metadata_hashes(std::slice::from_ref(name)).is_empty())
        .collect();
    assert_eq!(
        missing, expected,
        "only the first variant's hashed paths may be missing"
    );
    let first_missing = missing
        .first()
        .expect("the evicted variant must leave a missing path");
    assert!(
        message.contains(first_missing.as_str()),
        "the refusal must name the missing path {first_missing}: {message}"
    );

    // Built directly rather than through the preparation API, so the original
    // stamp is still in place when admission reads it. A rebuild that wrote a
    // fresh stamp could only ever agree with itself; this way the recorded
    // paths are the ones measured against.
    let rebuilt = cargo(&first, &["build", "--offline"])?;
    assert!(
        count_compiling(rebuilt.stderr.as_bytes()) > 0,
        "the unchanged request must be recompiled, not reused: {}",
        rebuilt.stderr
    );
    for name in &first_recorded {
        assert!(
            profile.join(name).is_file(),
            "the unchanged request must restore the recorded path {name}"
        );
    }
    assert_eq!(
        admission(&first)?,
        Admission::Reusable,
        "an unchanged request reproduces the names its stamp recorded"
    );
    Ok(())
}

/// An unchanged request rebuilds under its original paths in a clean target.
///
/// `cargo clean -p` removes every variant of the package, so this control uses
/// its own disposable target. The stamp is withdrawn before the comparison so
/// preparation records the tree Cargo has just rebuilt; comparing that record
/// with the original is what proves the hash and the output names are stable
/// for an unchanged request.
#[test]
fn an_unchanged_request_reproduces_its_recorded_paths() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let family = fixture.preparation("variant-a", "feature-a")?;
    prepare(&family, None)?;
    let before = recorded_paths(&family)?;
    assert_eq!(
        admission(&family)?,
        Admission::Reusable,
        "a just-prepared family must be reusable"
    );

    clean_package(&family)?;
    let rebuilt = cargo(&family, &["build", "--offline"])?;
    assert!(
        count_compiling(rebuilt.stderr.as_bytes()) > 0,
        "the cleaned package must be recompiled: {}",
        rebuilt.stderr
    );

    invalidate(&family)?;
    prepare(&family, None)?;
    assert_eq!(
        recorded_paths(&family)?,
        before,
        "an unchanged request must reproduce its recorded paths"
    );
    assert_eq!(
        admission(&family)?,
        Admission::Reusable,
        "the restored tree must be reusable against the original request"
    );
    Ok(())
}
