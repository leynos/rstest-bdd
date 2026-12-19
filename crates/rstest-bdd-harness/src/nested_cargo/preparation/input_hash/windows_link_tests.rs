//! Windows regressions for root-relative links and dotted file roots.
//!
//! The baseline walk followed a Windows root-relative symbolic link
//! (`\data\file`) through the operating system, including when one link in a
//! chain pointed at another. The capability walk must preserve that digest
//! without reopening a replaceable logical path. These cases install the
//! chain, verify the stored target really is root-relative, and compare the
//! digest against a test-local copy of the baseline's `std::fs` algorithm.
//!
//! Win32 also cancels a final `.` on a file root, so a `file/.` root legitimately
//! hashes as the file it names. The same-spelling baseline comparison pins that
//! digest rather than only asserting success.

use std::{
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash as _, Hasher},
    io,
    path::{Component, Path, PathBuf},
};

use super::{
    super::stamp::STAMP_VERSION,
    input_hash,
    markers::{
        CYCLE_MARKER,
        DIRECTORY_END,
        KIND_DIRECTORY,
        KIND_FILE,
        KIND_OTHER,
        KIND_SYMLINK,
        PROVENANCE_KIND,
        is_build_output,
    },
};

/// The digest the pre-capability `std::fs` walk produced for `roots`.
///
/// Kept beside the regression as the independent oracle: it follows links with
/// the operating system's own calls and reproduces the baseline's digest
/// grammar, so equality proves the capability walk still matches the behaviour
/// it replaced.
fn baseline_hash(roots: &[PathBuf]) -> io::Result<String> {
    let mut hasher = DefaultHasher::new();
    STAMP_VERSION.hash(&mut hasher);
    let mut ancestors = Vec::new();
    for root in roots {
        baseline_entry(root, &mut hasher, &mut ancestors)?;
    }
    Ok(format!("{:016x}", hasher.finish()))
}

/// Hash one baseline entry through `std::fs`.
fn baseline_entry(
    path: &Path,
    hasher: &mut impl Hasher,
    ancestors: &mut Vec<PathBuf>,
) -> io::Result<()> {
    let entry = fs::symlink_metadata(path)?;
    if entry.file_type().is_symlink() {
        KIND_SYMLINK.hash(hasher);
        return baseline_symlink(path, hasher, ancestors);
    }
    if entry.is_file() {
        KIND_FILE.hash(hasher);
        path.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .hash(hasher);
        if ancestors.is_empty() {
            PROVENANCE_KIND.hash(hasher);
            path.to_string_lossy().hash(hasher);
        }
        fs::read(path)?.hash(hasher);
        return Ok(());
    }
    if !entry.is_dir() {
        KIND_OTHER.hash(hasher);
        return Ok(());
    }
    KIND_DIRECTORY.hash(hasher);
    baseline_directory(path, hasher, ancestors)
}

/// Hash a baseline symbolic link by following it through the operating system.
fn baseline_symlink(
    path: &Path,
    hasher: &mut impl Hasher,
    ancestors: &mut Vec<PathBuf>,
) -> io::Result<()> {
    let target = fs::metadata(path)?;
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .hash(hasher);
    if target.is_dir() {
        return baseline_directory(path, hasher, ancestors);
    }
    if target.is_file() {
        fs::read(path)?.hash(hasher);
    }
    Ok(())
}

/// Hash a baseline directory in sorted path order.
fn baseline_directory(
    directory: &Path,
    hasher: &mut impl Hasher,
    ancestors: &mut Vec<PathBuf>,
) -> io::Result<()> {
    let identity = fs::canonicalize(directory)?;
    if ancestors.contains(&identity) {
        CYCLE_MARKER.hash(hasher);
        return Ok(());
    }
    ancestors.push(identity);
    let mut entries: Vec<PathBuf> = fs::read_dir(directory)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<io::Result<_>>()?;
    entries.sort();
    let outcome = baseline_entries(entries, hasher, ancestors);
    ancestors.pop();
    outcome
}

/// Hash a sorted baseline listing, skipping build output.
fn baseline_entries(
    entries: Vec<PathBuf>,
    hasher: &mut impl Hasher,
    ancestors: &mut Vec<PathBuf>,
) -> io::Result<()> {
    for path in entries {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if is_build_output(&name) {
            continue;
        }
        name.hash(hasher);
        baseline_entry(&path, hasher, ancestors)?;
    }
    DIRECTORY_END.hash(hasher);
    Ok(())
}

/// Spell `path` as a Windows root-relative path (`\data\file`).
fn root_relative_target(path: &Path) -> PathBuf {
    let mut relative = PathBuf::from(r"\");
    for component in path.components() {
        if let Component::Normal(part) = component {
            relative.push(part);
        }
    }
    relative
}

/// The kind of entry a root-relative chain link points at.
#[derive(Clone, Copy)]
enum ChainTarget {
    File,
    Directory,
}

impl ChainTarget {
    /// Create this kind of target under `data` and return its path.
    fn create(self, data: &Path) -> io::Result<PathBuf> {
        match self {
            Self::File => {
                let target = data.join("file");
                fs::write(&target, b"Feature: root-relative file")?;
                Ok(target)
            }
            Self::Directory => {
                fs::write(data.join("file"), b"Feature: root-relative directory")?;
                Ok(data.to_path_buf())
            }
        }
    }

    /// Create a symbolic link of this kind at `link` pointing at `target`.
    fn link(self, target: &Path, link: &Path) -> io::Result<()> {
        match self {
            Self::File => std::os::windows::fs::symlink_file(target, link),
            Self::Directory => std::os::windows::fs::symlink_dir(target, link),
        }
    }

    /// The word the assertion messages use for this kind.
    const fn label(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Directory => "directory",
        }
    }
}

/// Check a root-relative link chain of `kind` against the baseline digest.
///
/// `first` names `second` relatively and `second` stores the root-relative
/// spelling of a target under this test's temporary volume path. The stored
/// link target is checked first, so a platform that quietly rewrote it to an
/// absolute path would fail before the digest comparison could pass.
fn assert_root_relative_chain_matches(kind: ChainTarget) -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    let data = directory.path().join("data");
    fs::create_dir_all(&data)?;
    let target = kind.create(&data)?;
    let root_relative = root_relative_target(&target);

    let second = directory.path().join("second");
    kind.link(&root_relative, &second)?;
    let first = directory.path().join("first");
    kind.link(Path::new("second"), &first)?;

    let stored = fs::read_link(&second)?;
    assert_eq!(
        stored,
        root_relative,
        "the {} link must store the root-relative target verbatim",
        kind.label()
    );
    assert!(
        stored.has_root() && !stored.is_absolute(),
        "the stored {} target must be root-relative rather than absolute: {stored:?}",
        kind.label()
    );

    let root = directory.path().to_path_buf();
    let expected = baseline_hash(std::slice::from_ref(&root))?;
    let actual = input_hash(std::slice::from_ref(&root))?;
    assert_eq!(
        actual,
        expected,
        "a nested root-relative {} link chain must hash as the baseline did",
        kind.label()
    );
    Ok(())
}

/// A nested file link chain through a root-relative target matches the baseline.
#[test]
fn a_nested_root_relative_file_link_chain_matches_the_baseline() -> io::Result<()> {
    assert_root_relative_chain_matches(ChainTarget::File)
}

/// A nested directory link chain through a root-relative target matches the baseline.
///
/// The target is a directory, so the resolver must re-anchor at the volume
/// root and then walk the target directory's entries through handles.
#[test]
fn a_nested_root_relative_directory_link_chain_matches_the_baseline() -> io::Result<()> {
    assert_root_relative_chain_matches(ChainTarget::Directory)
}

/// A Windows `file/.` root hashes as the baseline did for the same spelling.
///
/// Win32 cancels the final `.`, so the path names the file; its original
/// spelling is still hashed as the named root's provenance.
#[test]
fn a_dotted_file_root_matches_the_baseline_digest() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    let file = directory.path().join("input");
    fs::write(&file, b"Feature: dotted root")?;
    let dotted = PathBuf::from(format!("{}/.", file.display()));

    let expected = baseline_hash(std::slice::from_ref(&dotted))?;
    let actual = input_hash(std::slice::from_ref(&dotted))?;
    assert_eq!(
        actual, expected,
        "a Windows `file/.` root must hash as the baseline did for the same spelling"
    );
    Ok(())
}
