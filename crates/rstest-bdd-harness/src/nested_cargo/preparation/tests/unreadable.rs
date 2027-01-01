//! A stamp that is present but cannot be read.
//!
//! This is the state neither "matching" nor "missing" describes, and the two
//! runners must reach different conclusions from it: under `nextest` it is a
//! refusal, because the tree may well be warm and the test process cannot
//! rebuild it; under plain `cargo test` it is a rebuild, because refusing
//! would leave a corrupt file with no in-process remedy. `prepare_now` has no
//! runner to consult at all, so it always replaces.

use std::fs;

use super::{super::stamp::stamp_path, scratch_preparation};
use crate::nested_cargo::{Preparation, PreparationSummary, ensure_prepared_building, prepare_now};

/// Write a stamp that exists but cannot be read as text.
///
/// Invalid UTF-8 makes `read_to_string` fail with `InvalidData`, which is the
/// same "present but unreadable" state a permission bit would produce, without
/// depending on the permission model — a suite running as root can read a file
/// whose mode is zero. The file is left in place rather than made a directory
/// so a later preparation can replace it, which is what the `cargo test` case
/// below needs to reach its successful end.
fn write_unreadable_stamp(preparation: &Preparation) -> std::io::Result<()> {
    fs::write(stamp_path(preparation), [0xff, 0xfe])
}

#[test]
fn nextest_reports_an_unreadable_stamp_rather_than_calling_it_missing() {
    // The two runners need opposite answers from an unreadable stamp, so the
    // branch that fails fast exists only at this boundary: the query in
    // `stamp` returns the error and decides nothing. Without this test the
    // nextest branch is unexercised, and it would be possible to report
    // "missing or stale" for a tree that is present but cannot be vouched
    // for — which sends the reader looking for an evicted directory.
    let (_directory, preparation, _environment) =
        scratch_preparation().expect("the scratch preparation fixture");
    write_unreadable_stamp(&preparation).expect("unreadable stamp");

    let error = ensure_prepared_building(&preparation, true, || {
        panic!("an unreadable stamp under nextest must not prepare")
    })
    .expect_err("an unreadable stamp must refuse the gate");
    let message = error.to_string();
    assert!(message.contains("exists but cannot be read"), "{message}");
    assert!(
        message.contains("make prepare-nested-fixtures"),
        "the message must still name the remedy: {message}"
    );
    assert!(
        !message.contains("missing or stale"),
        "an unreadable stamp must not be reported as a missing one: {message}"
    );
}

#[test]
fn cargo_test_prepares_again_behind_an_unreadable_stamp() {
    // The complement of the case above: under `cargo test` the same fact only
    // costs a rebuild, so the boundary must choose to prepare rather than
    // fail. Running the closure is what proves the branch was taken — had the
    // boundary failed fast, it would not have run.
    let (_directory, preparation, _environment) =
        scratch_preparation().expect("the scratch preparation fixture");
    write_unreadable_stamp(&preparation).expect("unreadable stamp");
    let mut runs = 0_u32;

    ensure_prepared_building(&preparation, false, || {
        runs += 1;
        Ok(PreparationSummary { compiled_units: 1 })
    })
    .expect("cargo test must recover from an unreadable stamp by preparing");

    assert_eq!(
        runs, 1,
        "under cargo test an unreadable stamp must lead to preparation, not a refusal"
    );
    // The replacement stamp is readable, so the next gate reuses it rather
    // than paying for the build again. An unreadable stamp that survived the
    // preparation would cost a rebuild on every single run.
    let mut runs_after = runs;
    ensure_prepared_building(&preparation, false, || {
        runs_after += 1;
        Ok(PreparationSummary::default())
    })
    .expect("the stamp written by the recovery must be reusable");
    assert_eq!(runs_after, runs, "the recovered stamp must be honoured");
}

/// Whether the process enforces search denial on `target`.
///
/// A directory whose mode denies search refuses every name beneath it with
/// `PermissionDenied`, even a name that does not exist, while a privileged
/// process reports `NotFound` instead. Matching `PermissionDenied` proves the
/// non-searchable mode took effect rather than only that the probed name is
/// absent.
#[cfg(target_os = "linux")]
fn has_search_denied(target: &std::path::Path) -> bool {
    matches!(
        fs::metadata(target.join("missing")),
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied
    )
}

/// How an outward stamp link spells its directory target.
#[cfg(target_os = "linux")]
#[derive(Clone, Copy)]
enum LinkKind {
    /// The absolute path of the linked directory.
    Absolute,
    /// A relative path ending in `.`, so the directory must be searched.
    RelativeDot,
}

/// A preparation whose stamp links to a sibling directory in the same root.
#[cfg(target_os = "linux")]
struct LinkedPreparation {
    _root: tempfile::TempDir,
    preparation: Preparation,
    target: std::path::PathBuf,
}

/// Build a preparation whose stamp links to `../shared/stamp` in its root.
///
/// The preparation and the linked directory share one temporary root so the
/// relative link can climb out of the preparation directory through the same
/// handle-bound parent step a real outward link takes. The profile target the
/// gate requires lives inside the preparation directory.
#[cfg(target_os = "linux")]
fn linked_preparation(kind: LinkKind) -> std::io::Result<LinkedPreparation> {
    let root = tempfile::tempdir()?;
    let preparation_dir = root.path().join("preparation");
    let shared = root.path().join("shared");
    fs::create_dir(&preparation_dir)?;
    fs::create_dir(&shared)?;
    let target = shared.join("stamp");
    fs::create_dir(&target)?;
    let profile_target = preparation_dir.join("target");
    super::populate_profile(&profile_target)?;
    let environment = super::environment_in(&profile_target)?;
    let preparation = super::preparation(&preparation_dir, &environment, "v", "hash")?;
    let link_text = match kind {
        LinkKind::Absolute => target.clone(),
        LinkKind::RelativeDot => std::path::PathBuf::from("../shared/stamp/."),
    };
    std::os::unix::fs::symlink(link_text, stamp_path(&preparation))?;
    Ok(LinkedPreparation {
        _root: root,
        preparation,
        target,
    })
}

/// Compare the public diagnostics for `linked` with the baseline refusal.
///
/// The linked directory is made readable but non-searchable, the mode is
/// proved enforced before comparing, and the mode is always restored so the
/// temporary tree can be removed. The baseline refusal's raw code must equal
/// `expected`, and its message must reach both the public `Admission::Unreadable`
/// text and the gate refusal.
#[cfg(target_os = "linux")]
fn compare_diagnostic(
    linked: &LinkedPreparation,
    expected: rustix::io::Errno,
    context: &str,
) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;

    use crate::nested_cargo::{Admission, Instruments, admit, ensure_prepared_building_reported};

    let stamp = stamp_path(&linked.preparation);
    fs::set_permissions(&linked.target, fs::Permissions::from_mode(0o444))?;
    let enforced = has_search_denied(&linked.target);
    let baseline = fs::read_to_string(&stamp);
    let admission = admit(&linked.preparation, true);
    let gate = ensure_prepared_building_reported(
        &linked.preparation,
        true,
        Instruments::new(|| Ok("rustc 1.0\n".to_owned()), |_: &str| {}),
        || panic!("an unreadable stamp under nextest must not prepare"),
    );
    fs::set_permissions(&linked.target, fs::Permissions::from_mode(0o755))?;
    if !enforced {
        return Ok(());
    }
    let baseline = baseline.expect_err("the baseline must refuse the directory stamp");
    assert_eq!(
        baseline.raw_os_error(),
        Some(expected.raw_os_error()),
        "{context}: the baseline must report the expected refusal"
    );
    let Admission::Unreadable(reported) = admission? else {
        panic!("{context}: nextest must report an unreadable directory stamp as unreadable");
    };
    assert_eq!(
        reported.error,
        baseline.to_string(),
        "{context}: the admission answer must carry the baseline's diagnostic text"
    );

    let gate = gate.expect_err("an unreadable stamp must refuse the gate");
    let message = gate.to_string();
    assert!(
        message.contains("exists but cannot be read"),
        "{context}: the gate refusal must still name the unreadable stamp: {message}"
    );
    assert!(
        message.contains(&baseline.to_string()),
        "{context}: the gate refusal must carry the baseline's diagnostic text: {message}"
    );
    Ok(())
}

/// An outward stamp link to a non-searchable directory keeps its diagnostic.
///
/// `std::fs::read_to_string` opens a readable directory for reading and fails
/// on the read with `EISDIR`. Reading a directory capability's `.` would need
/// search permission and report `EACCES` for a directory whose mode allows
/// reading but denies search. The link is resolved to the directory's name
/// below its parent so the open matches the baseline, and the public
/// `Admission::Unreadable` text and the gate refusal carry the baseline's
/// message.
#[cfg(target_os = "linux")]
#[test]
fn an_outward_stamp_link_to_a_directory_keeps_the_baseline_diagnostic() -> std::io::Result<()> {
    let linked = linked_preparation(LinkKind::Absolute)?;
    compare_diagnostic(
        &linked,
        rustix::io::Errno::ISDIR,
        "readable non-searchable directory",
    )
}

/// An outward stamp link ending in `.` keeps the baseline search refusal.
///
/// Resolving `../shared/stamp/.` makes the operating system search `stamp`
/// before it resolves `.`, so a readable but non-searchable directory is
/// `EACCES` rather than the `EISDIR` of the same directory named without the
/// dot. The public `Admission::Unreadable` text and the gate refusal must
/// carry that baseline diagnostic too.
#[cfg(target_os = "linux")]
#[test]
fn an_outward_stamp_link_ending_in_dot_keeps_the_baseline_diagnostic() -> std::io::Result<()> {
    let linked = linked_preparation(LinkKind::RelativeDot)?;
    compare_diagnostic(
        &linked,
        rustix::io::Errno::ACCESS,
        "non-searchable directory with final dot",
    )
}

#[test]
fn prepare_now_replaces_an_unreadable_stamp_and_leaves_a_reusable_one() {
    // `prepare_now` is the unconditional entry point the `make
    // prepare-nested-fixtures` target reaches, and it has no runner to consult:
    // it is always asked to prepare. An unreadable stamp must therefore not
    // stop it, and the stamp it writes must be *usable* afterwards — a
    // replacement that were itself unreadable would make every later gate
    // re-prepare forever, which is the failure mode the recovery exists to
    // prevent but one layer down.
    let (_directory, preparation, _environment) =
        scratch_preparation().expect("the scratch preparation fixture");
    write_unreadable_stamp(&preparation).expect("unreadable stamp");
    let mut builds = 0_u32;

    prepare_now(&preparation, || {
        builds += 1;
        Ok(PreparationSummary::default())
    })
    .expect("prepare_now must replace an unreadable stamp rather than refuse");

    assert_eq!(builds, 1, "an unreadable stamp must not count as prepared");

    // The stamp left behind describes the tree, so the gate accepts it without
    // running the closure again.
    let mut rebuilds = builds;
    ensure_prepared_building(&preparation, false, || {
        rebuilds += 1;
        Ok(PreparationSummary::default())
    })
    .expect("the stamp prepare_now wrote must be reusable");
    assert_eq!(
        rebuilds, builds,
        "prepare_now must leave a stamp the gate can read"
    );
}
