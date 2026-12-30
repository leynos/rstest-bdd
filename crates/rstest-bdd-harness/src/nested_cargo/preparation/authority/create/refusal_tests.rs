//! Baseline comparisons for creation refusals on symbolic links and files.
//!
//! These cases pin that the capability walk reports the same refusal as
//! `std::fs::create_dir_all` for a dangling link, a file, a link to a file and
//! a link loop at both the final and intermediate positions, including the raw
//! operating-system code and message callers inspect.

// The Linux baseline comparisons below are the only cases in this module;
// Windows keeps the type-checked compile path empty.
#[cfg(target_os = "linux")]
use std::{fs, io, path::Path};

#[cfg(target_os = "linux")]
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
        let Err(error) = create_dir_all(&capability_path) else {
            panic!("capability creation must refuse a dangling link");
        };
        assert_matching_refusal(&format!("tail {tail:?}"), &baseline, &error);
    }
    Ok(())
}

/// How one comparison case prepares its tree below each root.
#[cfg(target_os = "linux")]
type Setup = fn(&Path) -> io::Result<()>;

/// Compare one refusal with the baseline's, including the raw code and message.
#[cfg(target_os = "linux")]
fn assert_matching_refusal(name: &str, baseline: &io::Error, error: &io::Error) {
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

/// Compare one case's outcomes, asserting a matching refusal when both fail.
#[cfg(target_os = "linux")]
fn assert_same_outcome(
    name: &str,
    baseline: io::Result<()>,
    capability: io::Result<cap_std::fs::Dir>,
) {
    match (baseline, capability) {
        (Ok(()), Ok(_)) => {}
        (Err(baseline), Err(error)) => assert_matching_refusal(name, &baseline, &error),
        (baseline, capability) => {
            panic!("{name}: outcome mismatch: baseline={baseline:?} capability={capability:?}")
        }
    }
}

/// Run one case against the capability walk and the `std::fs` baseline.
#[cfg(target_os = "linux")]
fn run_case(name: &str, setup: Setup, relative: &str) -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    let baseline_root = directory.path().join("baseline");
    let capability_root = directory.path().join("capability");
    fs::create_dir(&baseline_root)?;
    fs::create_dir(&capability_root)?;
    setup(&baseline_root)?;
    setup(&capability_root)?;
    let baseline = fs::create_dir_all(baseline_root.join(relative));
    let capability = create_dir_all(&capability_root.join(relative));
    assert_same_outcome(name, baseline, capability);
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
    let file: Setup = |root| fs::write(root.join("entry"), b"x");
    let file_link: Setup = |root| {
        fs::write(root.join("target"), b"x")?;
        std::os::unix::fs::symlink("target", root.join("entry"))
    };
    let file_link_slash: Setup = |root| {
        fs::write(root.join("target"), b"x")?;
        std::os::unix::fs::symlink("target/", root.join("entry"))
    };
    let file_link_dot: Setup = |root| {
        fs::write(root.join("target"), b"x")?;
        std::os::unix::fs::symlink("target/.", root.join("entry"))
    };
    let dangling: Setup = |root| std::os::unix::fs::symlink("missing", root.join("entry"));
    let loop_link: Setup = |root| std::os::unix::fs::symlink("entry", root.join("entry"));
    let cases: &[(&str, Setup, &str)] = &[
        ("plain-file", file, "entry"),
        ("file-slash", file, "entry/"),
        ("file-child", file, "entry/stamp"),
        ("file-dotdot", file, "entry/.."),
        ("file-link", file_link, "entry"),
        ("file-link-child", file_link, "entry/stamp"),
        ("file-link-slash-child", file_link_slash, "entry/stamp"),
        ("file-link-dot-child", file_link_dot, "entry/stamp"),
        ("dangling-dotdot", dangling, "entry/.."),
        ("loop", loop_link, "entry"),
        ("loop-child", loop_link, "entry/stamp"),
    ];
    for (name, setup, relative) in cases {
        run_case(name, *setup, relative)?;
    }
    Ok(())
}
