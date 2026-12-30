//! Unit tests for the stamp's two-section encoding.
//!
//! Exercises [`render`], [`parse`] and [`matching_stamp`] from the parent
//! [`stamp`](super) module directly, without a prepared tree. That module
//! specifies how a fingerprint and the recorded artefact names are written to
//! one file and read back as a match or a stale stamp; the cases here pin the
//! encoding — a round trip that preserves every section, including an empty
//! one, and the comparison of a fingerprint against a stamp's text for the
//! break-terminated and bare forms. The parent module's gate and eviction
//! behaviour is covered by the sibling `artefacts` and `lifecycle` cases, which
//! reach this encoding only through a written stamp.

#[cfg(unix)]
use std::ffi::OsStr;
use std::path::PathBuf;

#[cfg(unix)]
use super::file::matching_stamp_within;
use super::{Fingerprint, Stamp, matching_stamp, parse, render, write_stamp};

/// The fingerprint text the round-trip cases compare against.
fn fingerprint_of(text: &str) -> Fingerprint { Fingerprint(text.to_owned()) }

/// A render/parse round trip preserves the fingerprint and every section.
#[test]
fn a_rendered_stamp_parses_back_to_what_was_written() {
    let fingerprint = fingerprint_of("version: 2\ntoolchain: release: 1.88.0\n");
    let recorded = vec![
        vec!["liba.rlib".to_owned(), "a.d".to_owned()],
        Vec::new(),
        vec!["probe".to_owned()],
    ];

    let text = render(&fingerprint, &recorded);
    let stamp = parse(text.as_str(), &fingerprint).expect("a stamp just rendered must parse");

    assert_eq!(
        stamp.recorded, recorded,
        "each section must keep its own names, including an empty one: the section index is how a \
         name is matched to the directory it belongs to"
    );
}

/// A fingerprint that does not terminate its own break still reads back.
///
/// `compose` always ends its text with `\n`, so in production every
/// `Fingerprint` is break-terminated and this case does not arise through the
/// caller path. It is reachable from the parser's own contract, though:
/// [`render`] supplies the separating newline when the text lacks one, and
/// [`super::format::strip_line_break`] falls back to the text unchanged when
/// there is no break to remove. That fallback is what makes the pair total, and this is
/// the only module that can test it — `fingerprint_of` builds the text
/// directly, whereas the sibling module's helpers go through `compose`.
///
/// Both sides have to be bare for the test to mean anything. A bare stamp
/// offered to a break-terminated expectation matches via the ordinary path,
/// because the expectation's own `\n` is the character `strip_line_break`
/// removes, so that comparison cannot fail however the fallback behaves.
#[test]
fn a_fingerprint_without_a_terminating_break_reads_back() {
    let fingerprint = fingerprint_of("inputs: h");

    let text = render(&fingerprint, &[vec!["liba.rlib".to_owned()]]);
    assert!(
        text.as_str()
            .starts_with("inputs: h\n@@ recorded-artefacts\n"),
        "render must supply the separating break itself: {:?}",
        text.as_str()
    );
    let stamp = parse(text.as_str(), &fingerprint).expect("a bare fingerprint must read back");

    assert_eq!(
        stamp.recorded,
        vec![vec!["liba.rlib".to_owned()]],
        "the fallback must not cost the recorded names"
    );
}

/// A different fingerprint does not match, even with the same names.
#[test]
fn a_changed_fingerprint_is_not_a_match() {
    let text = render(
        &fingerprint_of("inputs: old\n"),
        &[vec!["liba.rlib".to_owned()]],
    );
    assert!(
        parse(text.as_str(), &fingerprint_of("inputs: new\n")).is_none(),
        "a stamp must only describe the inputs it was written from"
    );
}

/// A version-1 stamp, which has no separator, is not a match.
#[test]
fn a_stamp_without_recorded_names_is_not_a_match() {
    let text = "version: 1\ntoolchain: release: 1.88.0\n";
    assert!(
        parse(text, &fingerprint_of(text)).is_none(),
        "a stamp that records no artefacts cannot answer whether they survive"
    );
}

/// The on-disk round trip, including the `None` for a missing file.
#[test]
fn a_written_stamp_is_found_and_a_missing_one_is_not() {
    let directory = tempfile::tempdir().expect("temp dir");
    let stamp = directory.path().join(".unit.rstest-bdd-prepared");
    assert!(
        matching_stamp(&stamp, &fingerprint_of("version: 2\n"))
            .expect("an absent stamp is not a read failure")
            .is_none(),
        "an absent stamp is not a match"
    );

    let fingerprint = fingerprint_of("version: 2\ntoolchain: release: 1.88.0\n");
    write_stamp(
        &stamp,
        &render(&fingerprint, &[vec!["liba.rlib".to_owned()]]),
    )
    .expect("write the stamp");

    let found: Stamp = matching_stamp(&stamp, &fingerprint)
        .expect("the stamp is readable")
        .expect("the stamp must match");
    assert_eq!(found.recorded, vec![vec!["liba.rlib".to_owned()]]);
    assert!(
        matching_stamp(
            &stamp,
            &fingerprint_of("version: 2\ntoolchain: release: 1.89.0\n")
        )
        .expect("the stamp is readable")
        .is_none(),
        "a stamp from another toolchain must not match"
    );
    assert!(
        !PathBuf::from(".unit.rstest-bdd-prepared").exists(),
        "the stamp must live where it was asked to"
    );
}

/// A stamp reached through an outward link still matches.
///
/// The preparation directory can hold the stamp as a symbolic link to another
/// tree, and `fs::read_to_string` followed it before the capability
/// conversion. A capability refuses to follow a link out of its root, so the
/// read must fall back to the authority boundary; otherwise a matching stamp
/// becomes unreadable and changes the admission outcome.
#[cfg(unix)]
#[test]
fn a_stamp_reached_through_an_outward_link_matches() {
    let preparation = tempfile::tempdir().expect("preparation directory");
    let shared = tempfile::tempdir().expect("shared directory");
    let fingerprint = fingerprint_of("version: 2\ntoolchain: release: 1.88.0\n");
    let target = shared.path().join("stamp");
    write_stamp(
        &target,
        &render(&fingerprint, &[vec!["liba.rlib".to_owned()]]),
    )
    .expect("write the shared stamp");
    let link = preparation.path().join(".unit.rstest-bdd-prepared");
    std::os::unix::fs::symlink(&target, &link).expect("link the stamp");

    let found = matching_stamp(&link, &fingerprint)
        .expect("a readable stamp is not a read failure")
        .expect("the linked stamp must match");

    assert_eq!(
        found.recorded,
        vec![vec!["liba.rlib".to_owned()]],
        "the linked stamp must contribute its recorded names"
    );
}

/// An outward stamp link is resolved from the directory handle that was opened.
///
/// After the preparation directory is renamed and replaced, the opened
/// capability still names the listed tree. Resolving its outward link from
/// that handle must read the listed stamp; reopening the logical path would
/// read the replacement's matching stamp and admit a tree it never examined.
#[cfg(unix)]
#[test]
fn an_outward_stamp_link_is_resolved_from_the_opened_directory() -> std::io::Result<()> {
    let root = tempfile::tempdir()?;
    let preparation = root.path().join("preparation");
    let shared = root.path().join("shared");
    std::fs::create_dir_all(&preparation)?;
    std::fs::create_dir_all(&shared)?;
    let fingerprint = fingerprint_of("version: 2\ntoolchain: release: 1.88.0\n");
    let stamp_name = ".unit.rstest-bdd-prepared";
    write_stamp(
        &shared.join("stamp"),
        &render(&fingerprint, &[vec!["lib-original".to_owned()]]),
    )?;
    std::os::unix::fs::symlink("../shared/stamp", preparation.join(stamp_name))?;
    let directory = super::super::authority::open_dir(&preparation)?;

    let moved = root.path().join("moved-preparation");
    std::fs::rename(&preparation, &moved)?;
    std::fs::create_dir_all(&preparation)?;
    let replacement_shared = root.path().join("shared-replacement");
    std::fs::create_dir_all(&replacement_shared)?;
    write_stamp(
        &replacement_shared.join("stamp"),
        &render(&fingerprint, &[vec!["lib-replacement".to_owned()]]),
    )?;
    std::os::unix::fs::symlink("../shared-replacement/stamp", preparation.join(stamp_name))?;

    let found = matching_stamp_within(&directory, OsStr::new(stamp_name), &fingerprint)?
        .expect("the listed outward stamp must match");

    assert_eq!(
        found.recorded,
        vec![vec!["lib-original".to_owned()]],
        "the opened directory's outward link must resolve to the listed tree"
    );
    let replacement = matching_stamp(&preparation.join(stamp_name), &fingerprint)?
        .expect("the replacement outward stamp must be readable for the control");
    assert_eq!(
        replacement.recorded,
        vec![vec!["lib-replacement".to_owned()]],
        "the replacement path must name a different tree, proving the setup exposes a reopen"
    );
    Ok(())
}

/// Writing a stamp creates the directory chain that will hold it.
///
/// A cold preparation stamps a directory that does not exist yet, and a
/// capability cannot create the directory it is opened on. This case pins that
/// the nested chain is created and the stamp lands at the requested path — the
/// behaviour `write_stamp` had when it called `std::fs::create_dir_all`.
#[test]
fn writing_a_stamp_creates_its_missing_directory() {
    let directory = tempfile::tempdir().expect("temp dir");
    let stamp = directory.path().join("a/b/c/.unit.rstest-bdd-prepared");
    let fingerprint = fingerprint_of("version: 2\ntoolchain: release: 1.88.0\n");

    write_stamp(&stamp, &render(&fingerprint, &[])).expect("write the stamp");

    assert!(
        stamp.is_file(),
        "the stamp must be written at the nested path: {}",
        stamp.display()
    );
    assert!(
        matching_stamp(&stamp, &fingerprint)
            .expect("the written stamp is readable")
            .is_some(),
        "the stamp created with its directory must read back as a match"
    );
}

/// An unreadable stamp reports its cause rather than passing as absent.
#[cfg(unix)]
#[test]
fn an_unreadable_stamp_is_reported_rather_than_treated_as_absent() {
    // Folding a read failure into `None` makes a stamp that may well describe a
    // warm tree indistinguishable from no stamp at all, so the rebuild it
    // causes has no visible reason. A symlink loop reaches that state without
    // any permission setup, which would not hold when the suite runs as root.
    let directory = tempfile::tempdir().expect("temp dir");
    let stamp = directory.path().join(".unit.rstest-bdd-prepared");
    std::os::unix::fs::symlink(&stamp, &stamp).expect("symlink loop");

    let error = match matching_stamp(&stamp, &fingerprint_of("version: 2\n")) {
        Err(error) => error,
        Ok(matching) => panic!(
            "a loop must be reported as a read failure, not as {}",
            if matching.is_some() {
                "a match"
            } else {
                "an absence"
            }
        ),
    };
    assert_ne!(
        error.kind(),
        std::io::ErrorKind::NotFound,
        "a loop is not an absence: {error}"
    );
}

/// An outward stamp link to a readable directory refuses as `std::fs` does.
///
/// The capability reads the directory through the handle the resolver opened,
/// so the operating system answers exactly as it answered
/// `std::fs::read_to_string`: `EISDIR` (raw code 21 on Linux). A synthetic
/// `IsADirectory` would drop the code, and building the error without reading
/// would miss the permission refusal the companion case checks.
#[cfg(target_os = "linux")]
#[test]
fn an_outward_stamp_link_to_a_directory_matches_the_baseline_refusal() -> std::io::Result<()> {
    let (_preparation, _shared, link) = linked_directory()?;
    let baseline = std::fs::read_to_string(&link)
        .expect_err("the baseline must refuse to read a readable directory as a stamp");
    let Err(error) = matching_stamp(&link, &fingerprint_of("version: 2\n")) else {
        panic!("a readable directory stamp must be reported as a read failure");
    };

    assert_eq!(
        error.kind(),
        baseline.kind(),
        "a readable directory must keep the baseline's kind: {error}"
    );
    assert_eq!(
        error.raw_os_error(),
        baseline.raw_os_error(),
        "a readable directory must keep the baseline's raw code: {error}"
    );
    assert_eq!(
        error.to_string(),
        baseline.to_string(),
        "a readable directory must carry the baseline's message: {error}"
    );
    Ok(())
}

/// A stamp link pointing at a readable directory and the trees holding it.
#[cfg(target_os = "linux")]
fn linked_directory() -> std::io::Result<(tempfile::TempDir, tempfile::TempDir, std::path::PathBuf)>
{
    let preparation = tempfile::tempdir()?;
    let shared = tempfile::tempdir()?;
    let target = shared.path().join("stamp");
    std::fs::create_dir(&target)?;
    let link = preparation.path().join(".unit.rstest-bdd-prepared");
    std::os::unix::fs::symlink(&target, &link)?;
    Ok((preparation, shared, link))
}

/// An outward stamp link to an unreadable directory refuses as `std::fs` does.
///
/// The capability on Linux opens a directory with `O_PATH`, which needs only
/// search permission on the parent, so a directory whose own mode denies read
/// is still resolved to a handle. Reading `.` through that handle must then
/// fail with the permission refusal `std::fs::read_to_string` reports, not with
/// the `EISDIR` a readable directory gives. The mode is restored before
/// returning so the temporary tree can be removed.
#[cfg(target_os = "linux")]
#[test]
fn an_outward_stamp_link_to_an_unreadable_directory_matches_the_baseline_refusal()
-> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;

    let preparation = tempfile::tempdir()?;
    let shared = tempfile::tempdir()?;
    let target = shared.path().join("stamp");
    std::fs::create_dir(&target)?;
    let link = preparation.path().join(".unit.rstest-bdd-prepared");
    std::os::unix::fs::symlink(&target, &link)?;
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o000))?;
    // A privileged process ignores the mode, so prove this one lacks read
    // access before comparing.
    let privileged = std::fs::read_dir(&target).is_ok();
    let baseline = std::fs::read_to_string(&link);
    let actual = matching_stamp(&link, &fingerprint_of("version: 2\n"));
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755))?;
    if privileged {
        return Ok(());
    }
    let baseline = baseline.expect_err("the baseline must refuse an unreadable directory");
    let Err(error) = actual else {
        panic!("an unreadable directory stamp must be reported as a read failure");
    };

    assert_eq!(
        error.kind(),
        baseline.kind(),
        "an unreadable directory must keep the baseline's kind: {error}"
    );
    assert_eq!(
        error.raw_os_error(),
        baseline.raw_os_error(),
        "an unreadable directory must keep the baseline's raw code: {error}"
    );
    assert_eq!(
        error.to_string(),
        baseline.to_string(),
        "an unreadable directory must carry the baseline's message: {error}"
    );
    Ok(())
}
