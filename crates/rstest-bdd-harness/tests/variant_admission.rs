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

use std::{
    collections::BTreeSet,
    io,
    path::{Path, PathBuf},
};

use rstest_bdd_harness::nested_cargo::{Admission, Preparation, count_compiling, invalidate};
use stamp::{evict_recorded, metadata_hashes, recorded_paths, stamp_bytes};
use support::{FEATURE, Fixture, admission, cargo, clean_package, nextest_refusal, prepare};

/// Assert the first family is reusable and return the hash its stamp records.
///
/// A preparation that records no hash, or more than one, is not the single
/// request this case is about; either failure names the recorded paths so the
/// fixture can be diagnosed.
fn assert_first_prepared(first: &Preparation, recorded: &[String]) -> io::Result<BTreeSet<String>> {
    let hashes = metadata_hashes(recorded);
    assert_eq!(
        hashes.len(),
        1,
        "the first build must record exactly its own metadata hash: {recorded:?}"
    );
    assert_eq!(
        admission(first)?,
        Admission::Reusable,
        "a just-prepared family must be reusable"
    );
    Ok(hashes)
}

/// Assert the sibling's preparation left the first family's claim untouched.
///
/// The stamp is a separate file, and the first variant's units coexist with the
/// second's, so both the bytes the stamp was written from and the tree it
/// vouches for must still answer for the first family.
fn assert_first_untouched_by_sibling(first: &Preparation, stamp: &[u8]) -> io::Result<()> {
    assert_eq!(
        stamp_bytes(first)?,
        stamp,
        "the sibling's preparation must not rewrite the first family's stamp"
    );
    assert_eq!(
        admission(first)?,
        Admission::Reusable,
        "both variants coexist, so the first family's files are still present"
    );
    Ok(())
}

/// Assert the second family added exactly one hash and return it with the
/// paths its stamp recorded.
///
/// Preparing the first family before the second keeps the second's hash out of
/// the first stamp while the second stamp records both variants, which is the
/// shared-profile state the selective eviction below starts from.
fn assert_second_variant_added(
    second: &Preparation,
    first_recorded: &[String],
    first_hashes: &BTreeSet<String>,
) -> io::Result<(String, Vec<String>)> {
    let recorded = recorded_paths(second)?;
    let hashes = metadata_hashes(&recorded);
    let mut new_hashes = hashes.difference(first_hashes).cloned();
    let Some(second_hash) = new_hashes.next() else {
        panic!("the second build must add a different metadata hash");
    };
    assert!(
        new_hashes.next().is_none(),
        "the second build must add exactly one new hash, got {hashes:?}"
    );
    assert!(
        first_recorded
            .iter()
            .all(|name| !name.contains(second_hash.as_str())),
        "the second family's hash must be absent from the first family's recorded paths"
    );
    Ok((second_hash, recorded))
}

/// The profile directory a preparation vouches for.
fn profile_of(preparation: &Preparation) -> PathBuf {
    let Some(profile) = preparation.artefacts.first() else {
        panic!("the fixture describes the profile its units land in");
    };
    profile.clone()
}

/// Evict the first variant and return the paths that went.
///
/// The eviction is selective: only the first variant's hashed files and unit
/// directory are removed. Admission must then refuse the first stamp, and the
/// missing set must be exactly the hashed paths the first stamp recorded — the
/// shared uplifted copy carries no hash and must remain.
fn evict_first_variant(
    profile: &Path,
    first: &Preparation,
    first_recorded: &[String],
) -> io::Result<Vec<String>> {
    evict_recorded(profile, first_recorded)?;
    assert_eq!(
        admission(first)?,
        Admission::NotPrepared,
        "a different feature selection must not answer for the evicted variant"
    );
    let missing: Vec<String> = first_recorded
        .iter()
        .filter(|name| !profile.join(name).exists())
        .cloned()
        .collect();
    let expected: Vec<String> = first_recorded
        .iter()
        .filter(|name| !metadata_hashes(std::slice::from_ref(name)).is_empty())
        .cloned()
        .collect();
    assert_eq!(
        missing, expected,
        "only the first variant's hashed paths may be missing"
    );
    Ok(missing)
}

/// Assert the sibling's hashed files survived the selective eviction.
fn assert_survivor_files(profile: &Path, second_recorded: &[String], second_hash: &str) {
    for name in second_recorded
        .iter()
        .filter(|name| name.contains(second_hash))
    {
        assert!(
            profile.join(name).is_file(),
            "the sibling's file must survive the selective eviction: {name}"
        );
    }
}

/// Assert the Nextest refusal names the first missing path.
///
/// The gate must refuse without invoking its build callback; `nextest_refusal`
/// panics if the callback runs. Naming a missing path is what tells the reader
/// this refusal came from the recorded-name layer rather than a structural
/// fault that would refuse any profile.
fn assert_nextest_refusal_names(first: &Preparation, missing: &[String]) -> io::Result<()> {
    let error = nextest_refusal(first)?;
    assert_eq!(
        error.kind(),
        io::ErrorKind::NotFound,
        "the Nextest gate must refuse an evicted stamp: {error}"
    );
    let message = error.to_string();
    let Some(first_missing) = missing.first() else {
        panic!("the evicted variant must leave a missing path");
    };
    assert!(
        message.contains(first_missing.as_str()),
        "the refusal must name the missing path {first_missing}: {message}"
    );
    Ok(())
}

/// Rebuild the first request directly and assert every recorded path returns.
///
/// The rebuild is a bare `cargo build`, not the preparation API, so the
/// original stamp is still in place when admission reads it. A rebuild that
/// wrote a fresh stamp could only agree with itself; this way the recorded
/// paths are the ones measured against.
fn assert_unchanged_rebuild_restores(
    first: &Preparation,
    profile: &Path,
    recorded: &[String],
) -> io::Result<()> {
    let rebuilt = cargo(first, &["build", "--offline"])?;
    assert!(
        count_compiling(rebuilt.stderr.as_bytes()) > 0,
        "the unchanged request must be recompiled, not reused: {}",
        rebuilt.stderr
    );
    for name in recorded {
        assert!(
            profile.join(name).is_file(),
            "the unchanged request must restore the recorded path {name}"
        );
    }
    assert_eq!(
        admission(first)?,
        Admission::Reusable,
        "an unchanged request reproduces the names its stamp recorded"
    );
    Ok(())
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
fn two_feature_variants_in_one_profile_admit_only_the_recorded_request() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let first = fixture.preparation("variant-a", "feature-a")?;
    let second = fixture.preparation("variant-b", "feature-b")?;

    prepare(&first, None)?;
    let first_stamp = stamp_bytes(&first)?;
    let first_recorded = recorded_paths(&first)?;
    let first_hashes = assert_first_prepared(&first, &first_recorded)?;

    prepare(&second, Some(FEATURE))?;
    assert_first_untouched_by_sibling(&first, &first_stamp)?;
    let (second_hash, second_recorded) =
        assert_second_variant_added(&second, &first_recorded, &first_hashes)?;

    let profile = profile_of(&first);
    let missing = evict_first_variant(&profile, &first, &first_recorded)?;
    assert_survivor_files(&profile, &second_recorded, &second_hash);
    assert_nextest_refusal_names(&first, &missing)?;
    assert_unchanged_rebuild_restores(&first, &profile, &first_recorded)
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
