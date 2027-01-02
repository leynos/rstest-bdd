//! Capability-scoped workspace-root access for feature indexing.
//!
//! This module owns the validated root capability shared by `ServerState` and
//! disk-backed feature indexing. The server retains the capability, while the
//! indexer receives already-read source text. Workspace-relative
//! path validation and capability-rooted file reads live here at the server
//! boundary rather than in the indexing domain.

use std::{
    fmt,
    path::{Component, Path},
};

use camino::{Utf8Path, Utf8PathBuf};
use cap_std::{ambient_authority, fs_utf8::Dir};
use rstest_bdd_patterns::source::{
    AdmissionError,
    SERVER_FEATURE_SOURCE_LIMITS,
    SourceLimits,
    read_feature_source,
};

use crate::{error::ServerError, indexing::FeatureIndexError};

/// Validated capability for reading files beneath one workspace root.
pub struct WorkspaceRoot {
    /// Validated UTF-8 path of the workspace root.
    path: Utf8PathBuf,
    /// Capability-scoped directory handle for the root.
    directory: Dir,
}

impl fmt::Debug for WorkspaceRoot {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("WorkspaceRoot")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl WorkspaceRoot {
    /// Open a capability-scoped directory rooted at `path`.
    ///
    /// # Errors
    ///
    /// Returns a [`ServerError`] when the path is not UTF-8 or the directory
    /// cannot be opened as an ambient capability. Opening is blocking and must
    /// run off the LSP executor.
    pub fn open(path: &Path) -> Result<Self, ServerError> {
        let path = Utf8Path::from_path(path)
            .ok_or_else(|| ServerError::WorkspaceRootNotUtf8(path.to_path_buf()))?
            .to_path_buf();
        let directory = Dir::open_ambient_dir(&path, ambient_authority())?;

        Ok(Self { path, directory })
    }

    /// Return the validated root path.
    #[must_use]
    pub fn path(&self) -> &Utf8Path { &self.path }

    /// Duplicate the directory capability for background file reads.
    ///
    /// The duplicated handle remains rooted at the same validated workspace
    /// boundary and therefore preserves the capability's path restrictions.
    pub(crate) fn try_clone(&self) -> std::io::Result<Self> {
        Ok(Self {
            path: self.path.clone(),
            directory: self.directory.try_clone()?,
        })
    }

    /// Validate and resolve a workspace-relative path without touching disk.
    fn checked_relative_path<'a>(&self, path: &'a Path) -> Result<&'a Utf8Path, FeatureIndexError> {
        let absolute = std::path::Path::new(self.path.as_str());
        let relative_path =
            path.strip_prefix(absolute)
                .map_err(|_| FeatureIndexError::OutsideWorkspaceRoot {
                    path: path.to_path_buf(),
                })?;
        if relative_path
            .components()
            .any(|component| matches!(component, Component::ParentDir))
        {
            return Err(FeatureIndexError::OutsideWorkspaceRoot {
                path: path.to_path_buf(),
            });
        }
        Utf8Path::from_path(relative_path).ok_or_else(|| FeatureIndexError::NonUtf8Path {
            path: path.to_path_buf(),
        })
    }

    /// Read a feature file beneath this workspace root through the retained
    /// capability using the shared bounded reader.
    ///
    /// The supplied path must resolve to a file beneath the workspace root:
    /// absolute paths outside the root, `..` traversal, and non-UTF-8 relative
    /// paths are rejected at this boundary before any filesystem access. On
    /// success the authored source text is returned without a trailing newline
    /// guarantee; callers feed it to `index_feature_source_owned`, which
    /// applies the canonical normalization after admission.
    ///
    /// # Errors
    ///
    /// Returns a [`FeatureIndexError`] when the path is outside the workspace
    /// root, is not valid UTF-8 relative to it, or the bounded reader rejects
    /// the stream as too large, malformed UTF-8, or an I/O failure.
    pub(crate) fn read_feature_source(&self, path: &Path) -> Result<String, FeatureIndexError> {
        self.read_feature_source_with_limits(path, SERVER_FEATURE_SOURCE_LIMITS)
    }

    /// Read a feature file with an explicit admission policy for tests.
    fn read_feature_source_with_limits(
        &self,
        path: &Path,
        limits: SourceLimits,
    ) -> Result<String, FeatureIndexError> {
        let relative_path = self.checked_relative_path(path)?;
        let mut file = self.directory.open(relative_path)?;
        read_feature_source(&mut file, limits).map_err(workspace_admission_error)
    }

    /// Read and index a disk-backed feature through the workspace capability.
    ///
    /// This is the single server-side adapter shared by immediate disk saves
    /// and deferred save replay: it owns path authority, bounded acquisition,
    /// and owned-buffer indexing.
    pub(crate) fn index_feature_file(
        &self,
        path: &Path,
    ) -> Result<crate::indexing::FeatureFileIndex, FeatureIndexError> {
        let source = self.read_feature_source(path)?;
        crate::indexing::index_feature_source_owned(path.to_path_buf(), source)
    }
}

/// Map shared source-admission failures into workspace feature errors.
fn workspace_admission_error(error: AdmissionError) -> FeatureIndexError {
    match error {
        AdmissionError::TooLarge {
            len,
            limit,
            domain: _,
        } => FeatureIndexError::SourceTooLarge { len, max: limit },
        AdmissionError::InvalidUtf8 { valid_up_to } => {
            FeatureIndexError::Read(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("feature source is not valid UTF-8 at byte {valid_up_to}"),
            ))
        }
        AdmissionError::Io(error) => FeatureIndexError::Read(error),
    }
}

#[cfg(test)]
mod tests {
    //! Unit tests for the workspace-root file-read adapter boundary.

    #[cfg(unix)]
    use std::ffi::OsString;
    #[cfg(unix)]
    use std::os::unix::ffi::OsStringExt;
    use std::path::PathBuf;

    use super::*;

    fn write_capability_file(
        workspace: &Path,
        name: &str,
        content: &[u8],
    ) -> std::io::Result<PathBuf> {
        let root = Utf8Path::from_path(workspace).ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "workspace path must be UTF-8",
            )
        })?;
        let directory = Dir::open_ambient_dir(root, ambient_authority())?;
        directory.write(name, content)?;
        Ok(workspace.join(name))
    }

    fn open_workspace_with_feature(
        workspace: &Path,
        name: &str,
        content: &str,
    ) -> std::io::Result<PathBuf> {
        write_capability_file(workspace, name, content.as_bytes())
    }

    #[test]
    fn reads_feature_source_beneath_workspace_root() {
        let workspace = tempfile::tempdir().expect("temp dir");
        let path = open_workspace_with_feature(workspace.path(), "demo.feature", "Feature: demo\n")
            .expect("write feature file");
        let root = WorkspaceRoot::open(workspace.path()).expect("open workspace root");

        let source = root.read_feature_source(&path).expect("read source");

        assert_eq!(source, "Feature: demo\n");
    }

    #[test]
    fn bounded_reader_applies_injected_raw_and_normalized_limits() {
        let workspace = tempfile::tempdir().expect("temp dir");
        let source = "Feature: demo\n";
        let path = open_workspace_with_feature(workspace.path(), "limits.feature", source)
            .expect("write feature file");
        let root = WorkspaceRoot::open(workspace.path()).expect("open workspace root");

        let exact = root
            .read_feature_source_with_limits(&path, SourceLimits::new(source.len(), None))
            .expect("exact raw fit is admitted");
        assert_eq!(exact, source, "the full feature must be returned");

        let excess = root
            .read_feature_source_with_limits(&path, SourceLimits::new(source.len() - 1, None))
            .expect_err("one byte over the raw cap must be rejected");
        assert!(
            matches!(
                excess,
                FeatureIndexError::SourceTooLarge { len, max }
                    if len == source.len() && max == source.len() - 1
            ),
            "raw excess reports the first rejected length: {excess:?}"
        );

        let short_path = open_workspace_with_feature(workspace.path(), "short.feature", "abc")
            .expect("write short feature");
        let admitted = root
            .read_feature_source_with_limits(&short_path, SourceLimits::new(100, Some(5)))
            .expect("normalized length 4 is below ceiling 5");
        assert_eq!(admitted, "abc", "the short source is returned unchanged");
        let ceiling = root
            .read_feature_source_with_limits(&short_path, SourceLimits::new(100, Some(4)))
            .expect_err("normalized length at the exclusive ceiling must be rejected");
        assert!(
            matches!(
                ceiling,
                FeatureIndexError::SourceTooLarge { len: 4, max: 4 }
            ),
            "normalized rejection reports the normalized length and ceiling: {ceiling:?}"
        );
    }

    #[test]
    fn bounded_reader_distinguishes_raw_excess_invalid_utf8_and_io_errors() {
        let workspace = tempfile::tempdir().expect("temp dir");
        let malformed =
            write_capability_file(workspace.path(), "malformed.feature", b"Feature: x\n\xff")
                .expect("write malformed feature file");
        let root = WorkspaceRoot::open(workspace.path()).expect("open workspace root");

        let invalid = root
            .read_feature_source(&malformed)
            .expect_err("malformed UTF-8 must be rejected");
        let FeatureIndexError::Read(io_error) = &invalid else {
            panic!("malformed UTF-8 must map to Read: {invalid:?}");
        };
        assert_eq!(
            io_error.kind(),
            std::io::ErrorKind::InvalidData,
            "malformed UTF-8 is an InvalidData read error"
        );

        let raw_excess = root
            .read_feature_source_with_limits(&malformed, SourceLimits::new(4, None))
            .expect_err("raw excess must be checked before UTF-8 validation");
        assert!(
            matches!(
                raw_excess,
                FeatureIndexError::SourceTooLarge { len: 5, max: 4 }
            ),
            "raw excess must take precedence over malformed UTF-8: {raw_excess:?}"
        );

        let missing = workspace.path().join("missing.feature");
        let missing_error = root
            .read_feature_source(&missing)
            .expect_err("missing file must fail");
        let FeatureIndexError::Read(io_error) = missing_error else {
            panic!("missing file must map to Read");
        };
        assert_eq!(
            io_error.kind(),
            std::io::ErrorKind::NotFound,
            "open failures must preserve their ErrorKind"
        );
    }

    #[test]
    fn index_feature_file_retains_one_normalized_source() {
        let workspace = tempfile::tempdir().expect("temp dir");
        let path = open_workspace_with_feature(
            workspace.path(),
            "retained.feature",
            "Feature: demo\n  Scenario: s\n    Given a message",
        )
        .expect("write feature file");
        let root = WorkspaceRoot::open(workspace.path()).expect("open workspace root");

        let index = root
            .index_feature_file(&path)
            .expect("workspace adapter indexes the feature");

        assert!(
            index.source().ends_with('\n'),
            "the retained source must end with the synthetic line feed"
        );
        assert_eq!(index.steps.len(), 1, "the step must be indexed");
    }

    #[test]
    fn rejects_path_outside_workspace_root() {
        let workspace = tempfile::tempdir().expect("temp dir");
        let outside = tempfile::tempdir().expect("outside temp dir");
        let path = open_workspace_with_feature(outside.path(), "outside.feature", "Feature: x\n")
            .expect("write feature file");
        let root = WorkspaceRoot::open(workspace.path()).expect("open workspace root");

        let error = root
            .read_feature_source(&path)
            .expect_err("reject outside path");

        assert!(matches!(
            error,
            FeatureIndexError::OutsideWorkspaceRoot { .. }
        ));
    }

    #[test]
    fn rejects_parent_traversal_outside_workspace_root() {
        let workspace = tempfile::tempdir().expect("temp dir");
        let path = workspace.path().join("../outside.feature");
        let root = WorkspaceRoot::open(workspace.path()).expect("open workspace root");

        let error = root
            .read_feature_source(&path)
            .expect_err("reject parent traversal");

        assert!(matches!(
            error,
            FeatureIndexError::OutsideWorkspaceRoot { .. }
        ));
    }

    #[cfg(unix)]
    #[test]
    fn rejects_non_utf8_relative_path() {
        let workspace = tempfile::tempdir().expect("temp dir");
        // The relative name carries non-UTF-8 bytes, so the byte-path
        // capability (not the `fs_utf8` wrapper) is the right writer here.
        let directory = cap_std::fs::Dir::open_ambient_dir(workspace.path(), ambient_authority())
            .expect("open workspace capability");
        directory.create_dir("dir").expect("create subdir");
        let bad_relative = PathBuf::from("dir").join(OsString::from_vec(vec![0xff, 0xfe]));
        directory
            .write(&bad_relative, b"Feature: x\n")
            .expect("write feature file");
        let bad = workspace.path().join(&bad_relative);
        let root = WorkspaceRoot::open(workspace.path()).expect("open workspace root");

        let error = root
            .read_feature_source(&bad)
            .expect_err("reject non-UTF-8 relative path");

        assert!(matches!(error, FeatureIndexError::NonUtf8Path { .. }));
    }
}
