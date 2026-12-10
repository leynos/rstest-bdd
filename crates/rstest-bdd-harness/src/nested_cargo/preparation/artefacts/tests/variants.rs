//! Two feature variants of one crate in one profile, with one evicted.
//!
//! A metadata hash is a digest of the compilation request, not a rebuild
//! generation. Two feature selections therefore produce two names that differ
//! only in the hash, and a gate that read the surviving name as the evicted
//! one's rebuild would admit a tree where the variant its stamp describes was
//! never built. The timed assertion behind the gate would then pay for that
//! build inside its own deadline.
//!
//! The names here are the classic `<profile>/deps` and `<profile>/.fingerprint`
//! shape, because that is the shape in which the removed rule could match: a
//! unit's hash sat inside the component being compared while everything around
//! it stayed the same. Cargo 1.100's per-unit layout repeats the hash in the
//! owning directory as well, so the same rule never matched there. A case
//! written only against the newer layout would pass with the rule present and
//! would therefore not guard the decision to remove it.

use std::{fs, path::Path};

use super::{preparation_with, profile_of};
use crate::nested_cargo::{
    Preparation,
    preparation::{
        artefacts::{Eviction, evicted, record},
        stamp::Stamp,
    },
};

/// The hash of the variant a family's stamp records.
const RECORDED_HASH: &str = "1111111111111111";

/// The hash of the sibling family's variant, built into the same profile.
const SIBLING_HASH: &str = "2222222222222222";

/// Write one build of the unit under `hash`, as rustc leaves it.
///
/// The `.d` record beside an `.rlib` is what makes the directory listing
/// discover the output at all; the fingerprint record underneath is the half
/// that says the output is current, and it is recorded too.
fn write_build(profile: &Path, hash: &str) -> std::io::Result<()> {
    let deps = profile.join("deps");
    fs::write(deps.join(format!("unit-{hash}.d")), b"dep-info")?;
    fs::write(deps.join(format!("libunit-{hash}.rlib")), b"unit")?;
    let records = profile.join(".fingerprint").join(format!("unit-{hash}"));
    fs::create_dir_all(&records)?;
    fs::write(records.join("lib-unit"), b"record")?;
    fs::write(records.join("lib-unit.json"), b"{}")?;
    Ok(())
}

/// Remove one build of the unit, leaving the sibling's variant in place.
fn remove_build(profile: &Path, hash: &str) -> std::io::Result<()> {
    let deps = profile.join("deps");
    fs::remove_file(deps.join(format!("unit-{hash}.d")))?;
    fs::remove_file(deps.join(format!("libunit-{hash}.rlib")))?;
    fs::remove_dir_all(profile.join(".fingerprint").join(format!("unit-{hash}")))
}

/// A family that stamps the shared profile under its own name and variant.
fn family(template: &Preparation, family: &str, variant: &str) -> Preparation {
    let mut preparation = template.clone();
    preparation.family = family.to_owned();
    preparation.variant = variant.to_owned();
    preparation
}

/// The names a preparation records for its single profile.
fn recorded_section(preparation: &Preparation) -> std::io::Result<Vec<String>> {
    let mut sections = record(preparation)?;
    let [section] = sections.as_mut_slice() else {
        panic!("the fixture describes exactly one profile");
    };
    Ok(std::mem::take(section))
}

/// The recorded names that belong to the variant under `hash`.
fn names_of(recorded: &[String], hash: &str) -> Vec<String> {
    recorded
        .iter()
        .filter(|name| name.contains(hash))
        .cloned()
        .collect()
}

/// A surviving variant must not satisfy the stamp for an evicted one.
///
/// One family prepared while only its variant existed, so its stamp records
/// that variant's names. Another family then evicts them — `cargo clean -p`
/// does exactly this — and builds a different feature selection into the same
/// profile. The two names agree on directory, stem and suffix and differ only
/// in the metadata hash. The recorded stamp must report its own names missing:
/// the surviving variant proves a different compilation request was built, not
/// that the recorded one was rebuilt.
#[test]
fn a_surviving_feature_variant_does_not_answer_for_an_evicted_one() -> std::io::Result<()> {
    let (_directory, template) = preparation_with(&[("checked", "rmeta")])?;
    let profile = profile_of(&template)?;
    let first = family(&template, "variant-a", "feature-a");
    let second = family(&template, "variant-b", "feature-b");

    // The first family prepared while only its variant existed, so its stamp
    // records that variant and nothing the sibling would later build.
    write_build(&profile, RECORDED_HASH)?;
    let recorded = recorded_section(&first)?;
    let expected = names_of(&recorded, RECORDED_HASH);
    assert!(
        !expected.is_empty(),
        "the fixture must record the variant it wrote: {recorded:?}"
    );

    // The sibling's build: the recorded variant goes, and a different request
    // for the same crate takes its place under another hash.
    remove_build(&profile, RECORDED_HASH)?;
    write_build(&profile, SIBLING_HASH)?;

    let evictions = evicted(
        &first,
        Some(&Stamp {
            recorded: vec![recorded],
        }),
    )?;
    let [Eviction { missing, .. }] = evictions.as_slice() else {
        panic!("the evicted variant must refuse the stamp, got {evictions:?}");
    };
    assert_eq!(
        missing, &expected,
        "the sibling's variant must not answer for the evicted one's names"
    );

    // The other side of the boundary: the sibling's own stamp records the
    // variant it built, and that variant is still there. Removing the old
    // exception must not make a legitimate prepared family fail.
    let sibling = recorded_section(&second)?;
    assert!(
        !names_of(&sibling, SIBLING_HASH).is_empty(),
        "the sibling's stamp must record the variant it built: {sibling:?}"
    );
    assert!(
        evicted(
            &second,
            Some(&Stamp {
                recorded: vec![sibling]
            })
        )?
        .is_empty(),
        "a family whose own variant is present must stay admitted"
    );
    Ok(())
}
