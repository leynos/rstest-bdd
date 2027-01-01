//! Capability-scoped temporary fixtures for the DocString loader tests.
//!
//! The loader reads feature files through a `cap_std::fs_utf8::Dir`
//! capability, so the tests write and remove their fixtures through the same
//! boundary. Each fixture owns its temporary directory, keeping it alive until
//! the test drops it.

use camino::Utf8PathBuf;
use cap_std::{ambient_authority, fs_utf8::Dir};
use tempfile::TempDir;

/// An owned temporary directory and a capability rooted at it.
pub(super) struct LoaderFixture {
    /// Keeps the temporary directory alive until the fixture is dropped.
    _temp: TempDir,
    /// Absolute UTF-8 path of the temporary directory.
    root: Utf8PathBuf,
    /// Directory capability rooted at `root`.
    capability: Dir,
}

impl LoaderFixture {
    /// Create a fresh temporary directory and open a capability to it.
    pub(super) fn new() -> std::io::Result<Self> {
        let temp = tempfile::tempdir()?;
        let root = Utf8PathBuf::from_path_buf(temp.path().to_path_buf()).map_err(|path| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!(
                    "temporary directory path is not valid UTF-8: {}",
                    path.display()
                ),
            )
        })?;
        let capability = Dir::open_ambient_dir(&root, ambient_authority())?;
        Ok(Self {
            _temp: temp,
            root,
            capability,
        })
    }

    /// The absolute path of `relative` inside the temporary directory.
    // Only the Unix symlink test calls `path` directly; other targets only
    // reach it through `write`.
    #[cfg_attr(
        not(unix),
        expect(dead_code, reason = "only the symlink test calls it")
    )]
    pub(super) fn path(&self, relative: &str) -> Utf8PathBuf { self.root.join(relative) }

    /// Write `contents` to `relative` through the directory capability.
    pub(super) fn write(&self, relative: &str, contents: &str) -> std::io::Result<Utf8PathBuf> {
        self.capability.write(relative, contents)?;
        Ok(self.path(relative))
    }

    /// Create the directory `relative` (and its parents) through the capability.
    #[cfg(unix)]
    pub(super) fn create_dir_all(&self, relative: &str) -> std::io::Result<()> {
        self.capability.create_dir_all(relative)
    }

    /// Remove the file `relative` through the directory capability.
    #[cfg(unix)]
    pub(super) fn remove_file(&self, relative: &str) -> std::io::Result<()> {
        self.capability.remove_file(relative)
    }
}
