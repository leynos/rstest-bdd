//! The two real Cargo experiments the preparation test runs and records.
//!
//! Each experiment compiles a tiny fixture crate in its own disposable target.
//! The shared-profile experiment prepares two feature variants, evicts only the
//! first variant's hashed paths, checks the Nextest refusal, and rebuilds the
//! first request directly. The clean-and-rebuild control prepares one variant,
//! runs `cargo clean -p`, rebuilds directly, refreshes the stamp and checks the
//! recorded paths are reproduced. Both run inside one 75-minute `Deadline`,
//! every spawn capped by the shared 25-minute preparation command bound and by
//! what is left of that budget.

use std::{
    collections::BTreeSet,
    io,
    path::{Path, PathBuf},
};

use rstest_bdd_harness::nested_cargo::{Admission, Deadline, Preparation, invalidate};
use serde::{Deserialize, Serialize};

use super::{
    record::Observed,
    stamp::{evict_recorded, metadata_hashes, recorded_paths, stamp_bytes},
    support::{
        FEATURE,
        Fixture,
        Invocation,
        admission,
        cargo_within,
        clean_package_within,
        nextest_refusal,
        prepare_within,
    },
};

/// Observations from the shared-profile experiment.
///
/// More than three independent yes/no observations are recorded, each
/// asserted separately by the readers: they are independent facts about
/// different stages of the experiment, not a state machine.
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent observations asserted separately by the readers"
)]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct ExperimentA {
    /// The metadata hash the first family's stamp recorded.
    pub(super) first_hash: String,
    /// The new metadata hash the second build added.
    pub(super) second_hash: String,
    /// Units the first preparation compiled.
    pub(super) first_build_units: usize,
    /// Units the second preparation compiled.
    pub(super) second_build_units: usize,
    /// Whether the first family was reusable immediately after its build.
    pub(super) first_admitted: bool,
    /// Whether the sibling's preparation left the first stamp byte-identical.
    pub(super) stamp_unchanged: bool,
    /// Whether the first family was still reusable after the sibling's build.
    pub(super) first_admitted_after_sibling: bool,
    /// Whether the second stamp added exactly one new hash and none leaked into
    /// the first family's recorded paths.
    pub(super) second_added_one_hash: bool,
    /// Whether admission refused the evicted first family.
    pub(super) evicted_admission_refused: bool,
    /// The hashed paths missing after selective eviction, in recorded order.
    pub(super) evicted_missing: Vec<String>,
    /// The first family's hashed paths that should be missing, in order.
    pub(super) expected_missing: Vec<String>,
    /// The sibling's hashed paths that must survive the selective eviction.
    pub(super) expected_survivors: Vec<String>,
    /// The sibling's hashed paths that did not survive, in recorded order.
    pub(super) evicted_survivors: Vec<String>,
    /// The error kind the Nextest gate reported for the evicted stamp.
    pub(super) nextest_refusal_kind: String,
    /// Whether the gate's build callback ran during that refusal.
    pub(super) nextest_refusal_callback_invoked: bool,
    /// Whether that refusal named the first missing path.
    pub(super) nextest_refusal_names_missing: bool,
    /// Units the direct rebuild compiled.
    pub(super) rebuild_units: usize,
    /// Whether every originally recorded path exists after the rebuild.
    pub(super) restored_paths: bool,
    /// Whether admission was reusable after the rebuild without a new stamp.
    pub(super) restored_admission: bool,
}

/// Observations from the clean-and-rebuild control.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct ExperimentB {
    /// Paths the original stamp recorded before cleaning.
    pub(super) before_paths: Vec<String>,
    /// Whether the just-prepared family was reusable.
    pub(super) initial_admission: bool,
    /// Units the `cargo clean` command reported (`Compiling` lines).
    pub(super) clean_compiling: usize,
    /// Units the direct rebuild after cleaning compiled.
    pub(super) rebuild_units: usize,
    /// Paths the refreshed stamp recorded after the rebuild.
    pub(super) after_paths: Vec<String>,
    /// Units the stamp-refresh preparation compiled.
    pub(super) refreshed_units: usize,
    /// Whether admission was reusable after the refresh.
    pub(super) restored_admission: bool,
}

impl ExperimentA {
    #[cfg(test)]
    pub(super) fn sample() -> Self {
        Self {
            first_hash: "1111111111111111".to_owned(),
            second_hash: "2222222222222222".to_owned(),
            first_build_units: 1,
            second_build_units: 1,
            first_admitted: true,
            stamp_unchanged: true,
            first_admitted_after_sibling: true,
            second_added_one_hash: true,
            evicted_admission_refused: true,
            evicted_missing: vec!["build/variant-fixture/1111111111111111/out/lib.rlib".to_owned()],
            expected_missing: vec![
                "build/variant-fixture/1111111111111111/out/lib.rlib".to_owned(),
            ],
            expected_survivors: vec![
                "build/variant-fixture/2222222222222222/out/lib.rlib".to_owned(),
            ],
            evicted_survivors: Vec::new(),
            nextest_refusal_kind: "NotFound".to_owned(),
            nextest_refusal_callback_invoked: false,
            nextest_refusal_names_missing: true,
            rebuild_units: 1,
            restored_paths: true,
            restored_admission: true,
        }
    }
}

impl ExperimentB {
    #[cfg(test)]
    pub(super) fn sample() -> Self {
        Self {
            before_paths: vec!["a".to_owned()],
            initial_admission: true,
            clean_compiling: 0,
            rebuild_units: 2,
            after_paths: vec!["a".to_owned()],
            refreshed_units: 1,
            restored_admission: true,
        }
    }
}

/// Run both experiments under one shared deadline.
///
/// A failure propagates as an error; the caller has already discarded any
/// previous record, so no current record survives a failed or interrupted run.
pub(super) fn run_both(deadline: Deadline) -> io::Result<Observed> {
    Ok(Observed {
        variants: run_variants(deadline)?,
        rebuild: run_rebuild(deadline)?,
    })
}

/// Run the shared-profile experiment and observe what Cargo did.
fn run_variants(deadline: Deadline) -> io::Result<ExperimentA> {
    let fixture = Fixture::new()?;
    let first = fixture.preparation("variant-a", "feature-a")?;
    let second = fixture.preparation("variant-b", "feature-b")?;

    let first_build_units = prepare_within(&fixture, &first, None, deadline)?;
    let first_stamp = stamp_bytes(&first)?;
    let first_recorded = recorded_paths(&first)?;
    let first_hashes = metadata_hashes(&first_recorded);
    let first_hash = single_hash(&first_hashes, &first_recorded)?;
    let first_admitted = admission(&first)? == Admission::Reusable;

    let second_build_units = prepare_within(&fixture, &second, Some(FEATURE), deadline)?;
    let stamp_unchanged = stamp_bytes(&first)? == first_stamp;
    let first_admitted_after_sibling = admission(&first)? == Admission::Reusable;
    let second_recorded = recorded_paths(&second)?;
    let second_hash = new_second_hash(&metadata_hashes(&second_recorded), &first_hashes)?;
    let second_added_one_hash = !first_recorded
        .iter()
        .any(|name| name.contains(second_hash.as_str()));

    let profile = profile_of(&first)?;
    evict_recorded(&profile, &first_recorded)?;
    let evicted_admission_refused = admission(&first)? == Admission::NotPrepared;
    let evicted_missing = missing_paths(&profile, &first_recorded);
    let expected_missing = hashed_paths(&first_recorded);
    let expected_survivors: Vec<String> = hashed_paths(&second_recorded)
        .into_iter()
        .filter(|name| name.contains(second_hash.as_str()))
        .collect();
    let evicted_survivors = missing_paths(&profile, &expected_survivors);
    let (refusal, nextest_refusal_callback_invoked) = nextest_refusal(&first)?;
    let nextest_refusal_kind = format!("{:?}", refusal.kind());
    let nextest_refusal_names_missing = evicted_missing
        .first()
        .is_some_and(|name| refusal.to_string().contains(name.as_str()));

    let rebuilt = cargo_within(
        &Invocation {
            fixture: &fixture,
            preparation: &first,
            step: "first-rebuild",
        },
        &["build", "--offline"],
        deadline,
    )?;
    let rebuild_units =
        rstest_bdd_harness::nested_cargo::count_compiling(rebuilt.stderr.as_bytes());
    let restored_paths = all_paths_present(&profile, &first_recorded);
    let restored_admission = admission(&first)? == Admission::Reusable;

    Ok(ExperimentA {
        first_hash,
        second_hash,
        first_build_units,
        second_build_units,
        first_admitted,
        stamp_unchanged,
        first_admitted_after_sibling,
        second_added_one_hash,
        evicted_admission_refused,
        evicted_missing,
        expected_missing,
        expected_survivors,
        evicted_survivors,
        nextest_refusal_kind,
        nextest_refusal_callback_invoked,
        nextest_refusal_names_missing,
        rebuild_units,
        restored_paths,
        restored_admission,
    })
}

/// The single metadata hash the second build added beyond the first's.
fn new_second_hash(
    second_hashes: &BTreeSet<String>,
    first_hashes: &BTreeSet<String>,
) -> io::Result<String> {
    let new_hashes: Vec<String> = second_hashes.difference(first_hashes).cloned().collect();
    let [second_hash] = new_hashes.as_slice() else {
        return Err(io::Error::other(format!(
            "the second build must add exactly one different metadata hash, got {new_hashes:?}"
        )));
    };
    Ok(second_hash.clone())
}

/// The recorded names whose file is no longer present under `profile`.
///
/// A recorded artefact is a file, so a directory sitting at the path counts as
/// missing rather than as a survivor: the original assertion required a file,
/// and the same predicate is used by [`all_paths_present`].
fn missing_paths(profile: &Path, recorded: &[String]) -> Vec<String> {
    recorded
        .iter()
        .filter(|name| !profile.join(name).is_file())
        .cloned()
        .collect()
}

/// The recorded names that carry a metadata hash.
fn hashed_paths(recorded: &[String]) -> Vec<String> {
    recorded
        .iter()
        .filter(|name| !metadata_hashes(std::slice::from_ref(name)).is_empty())
        .cloned()
        .collect()
}

/// Whether every recorded name exists under `profile`.
fn all_paths_present(profile: &Path, recorded: &[String]) -> bool {
    recorded.iter().all(|name| profile.join(name).is_file())
}

/// Run the clean-and-rebuild control and observe what Cargo did.
fn run_rebuild(deadline: Deadline) -> io::Result<ExperimentB> {
    let fixture = Fixture::new()?;
    let family = fixture.preparation("variant-a", "feature-a")?;
    prepare_within(&fixture, &family, None, deadline)?;
    let before_paths = recorded_paths(&family)?;
    let initial_admission = admission(&family)? == Admission::Reusable;

    let cleaned = clean_package_within(&fixture, &family, deadline)?;
    let clean_compiling =
        rstest_bdd_harness::nested_cargo::count_compiling(cleaned.stderr.as_bytes());
    let rebuilt = cargo_within(
        &Invocation {
            fixture: &fixture,
            preparation: &family,
            step: "control-rebuild",
        },
        &["build", "--offline"],
        deadline,
    )?;
    let rebuild_units =
        rstest_bdd_harness::nested_cargo::count_compiling(rebuilt.stderr.as_bytes());

    invalidate(&family)?;
    let refreshed_units = prepare_within(&fixture, &family, None, deadline)?;
    let after_paths = recorded_paths(&family)?;
    let restored_admission = admission(&family)? == Admission::Reusable;

    Ok(ExperimentB {
        before_paths,
        initial_admission,
        clean_compiling,
        rebuild_units,
        after_paths,
        refreshed_units,
        restored_admission,
    })
}

/// The single metadata hash a family's recorded paths carry.
fn single_hash(hashes: &BTreeSet<String>, recorded: &[String]) -> io::Result<String> {
    let mut iter = hashes.iter();
    let Some(hash) = iter.next() else {
        return Err(io::Error::other(format!(
            "the first build must record a metadata hash: {recorded:?}"
        )));
    };
    if iter.next().is_some() {
        return Err(io::Error::other(format!(
            "the first build must record exactly its own metadata hash: {recorded:?}"
        )));
    }
    Ok(hash.clone())
}

/// The profile directory a preparation vouches for.
fn profile_of(preparation: &Preparation) -> io::Result<PathBuf> {
    preparation
        .artefacts
        .first()
        .cloned()
        .ok_or_else(|| io::Error::other("the fixture describes the profile its units land in"))
}

#[cfg(test)]
#[path = "experiment_tests.rs"]
mod tests;
