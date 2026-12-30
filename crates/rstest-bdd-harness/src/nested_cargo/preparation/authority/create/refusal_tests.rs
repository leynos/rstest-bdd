//! Baseline comparisons for creation refusals on symbolic links and files.
//!
//! These cases pin that the capability walk reports the same refusal as
//! `std::fs::create_dir_all` for a dangling link, a file, a link to a file and
//! a link loop at both the final and intermediate positions, including the raw
//! operating-system code and message callers inspect.

use std::{fs, io, path::Path};

use super::create_dir_all;

/// A dangling link in the stamp-directory path refuses creation as the baseline.
///
/// `std::fs::create_dir_all` runs `mkdir` on the link's spelling, which reports
/// `EEXIST` for the dangling link entry itself; resolving the target through
/// the capability reports the missing target as `NotFound` instead. Both the
/// final `link` and an intermediate `link/stamp` must keep the baseline's raw
/// code so `write_stamp`'s callers see the same refusal.
#[cfg(target_os = "linux")]
#[test]
fn create_dir_all_refuses_a_dangling_link_as_the_baseline() -> io::Result<()> {
    for tail in ["", "/stamp"] {
        let directory = tempfile::tempdir()?;
        let baseline_root = directory.path().join("baseline");
        let capability_root = directory.path().join("capability");
        fs::create_dir(&baseline_root)?;
        fs::create_dir(&capability_root)?;
        std::os::unix::fs::symlink("missing", baseline_root.join("link"))?;
        std::os::unix::fs::symlink("missing", capability_root.join("link"))?;
        let baseline_path = baseline_root.join(format!("link{tail}"));
        let capability_path = capability_root.join(format!("link{tail}"));
        let baseline = fs::create_dir_all(&baseline_path)
            .expect_err("the baseline must refuse a dangling link");
        let error = match create_dir_all(&capability_path) {
            Ok(_) => panic!("capability creation must refuse a dangling link"),
            Err(error) => error,
        };
        assert_eq!(
            error.kind(),
            baseline.kind(),
            "tail {tail:?}: the refusal must keep the baseline's kind: {error}"
        );
        assert_eq!(
            error.raw_os_error(),
            baseline.raw_os_error(),
            "tail {tail:?}: the refusal must keep the baseline's raw code: {error}"
        );
        assert_eq!(
            error.to_string(),
            baseline.to_string(),
            "tail {tail:?}: the refusal must carry the baseline's message: {error}"
        );
    }
    Ok(())
}

/// A non-directory final component refuses creation as the baseline does.
///
/// `mkdir` on an existing file, a link to a file, or a self-referential loop
/// reports `EEXIST`; `std::fs::create_dir_all` accepts that only when `is_dir`
/// finds a directory, so all three are `AlreadyExists` at the end of the path
/// and `NotADirectory` when the path continues. A trailing `..` spelling is
/// compared as well, because `Path::components` normalizes it away.
#[cfg(target_os = "linux")]
#[test]
fn create_dir_all_matches_baseline_refusals_for_non_directories() -> io::Result<()> {
    type Setup = fn(&Path) -> io::Result<()>;
    let cases: &[(&str, Setup, &str)] = &[
        (
            "plain-file",
            |root| fs::write(root.join("entry"), b"x"),
            "entry",
        ),
        (
            "file-slash",
            |root| fs::write(root.join("entry"), b"x"),
            "entry/",
        ),
        (
            "file-child",
            |root| fs::write(root.join("entry"), b"x"),
            "entry/stamp",
        ),
        (
            "file-dotdot",
            |root| fs::write(root.join("entry"), b"x"),
            "entry/..",
        ),
        (
            "file-link",
            |root| {
                fs::write(root.join("target"), b"x")?;
                std::os::unix::fs::symlink("target", root.join("entry"))
            },
            "entry",
        ),
        (
            "file-link-child",
            |root| {
                fs::write(root.join("target"), b"x")?;
                std::os::unix::fs::symlink("target", root.join("entry"))
            },
            "entry/stamp",
        ),
        (
            "dangling-dotdot",
            |root| std::os::unix::fs::symlink("missing", root.join("entry")),
            "entry/..",
        ),
        (
            "loop",
            |root| std::os::unix::fs::symlink("entry", root.join("entry")),
            "entry",
        ),
        (
            "loop-child",
            |root| std::os::unix::fs::symlink("entry", root.join("entry")),
            "entry/stamp",
        ),
    ];
    for (name, setup, relative) in cases {
        let directory = tempfile::tempdir()?;
        let baseline_root = directory.path().join("baseline");
        let capability_root = directory.path().join("capability");
        fs::create_dir(&baseline_root)?;
        fs::create_dir(&capability_root)?;
        setup(&baseline_root)?;
        setup(&capability_root)?;
        let baseline = fs::create_dir_all(baseline_root.join(relative));
        let capability = create_dir_all(&capability_root.join(relative));
        match (baseline, capability) {
            (Ok(()), Ok(_)) => {}
            (Err(baseline), Err(error)) => {
                assert_eq!(
                    error.kind(),
                    baseline.kind(),
                    "{name}: the refusal must keep the baseline's kind: {error}"
                );
                assert_eq!(
                    error.raw_os_error(),
                    baseline.raw_os_error(),
                    "{name}: the refusal must keep the baseline's raw code: {error}"
                );
                assert_eq!(
                    error.to_string(),
                    baseline.to_string(),
                    "{name}: the refusal must carry the baseline's message: {error}"
                );
            }
            (baseline, capability) => {
                panic!("{name}: outcome mismatch: baseline={baseline:?} capability={capability:?}")
            }
        }
    }
    Ok(())
}
