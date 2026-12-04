//! In-memory workspace model for discovery property tests.

use super::*;

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum FailureSite {
    /// Fails the required workspace-root directory read.
    WorkspaceReadDirectory,
    /// Fails required workspace-root directory-entry iteration.
    WorkspaceDirectoryEntry,
    /// Fails a required recursive feature-directory read.
    RecursiveDirectoryRead,
    /// Fails required entry iteration in a recursive feature directory.
    RecursiveDirectoryEntry,
    /// Fails required crate-directory metadata.
    CrateDirectoryMetadata,
    /// Fails required crate-manifest metadata.
    CrateManifestMetadata,
    /// Fails the optional `tests/features` metadata probe.
    OptionalTestsFeaturesMetadata,
    /// Fails the optional workspace `features` metadata probe.
    OptionalWorkspaceFeaturesMetadata,
    /// Fails an optional crate-manifest metadata probe.
    OptionalCrateManifestMetadata,
}
/// Nested feature directory reached by every generated property-test workspace.
const RECURSIVE_FAILURE_DIRECTORY: &str = "workspace/crate/tests/features/nested-0-0";

/// Supplies a bounded in-memory filesystem model for discovery properties.
pub(crate) struct InMemoryDirectoryReader {
    entries: BTreeMap<PathBuf, Vec<PathBuf>>,
    directories: BTreeSet<PathBuf>,
    files: BTreeSet<PathBuf>,
    failure: Option<(FailureSite, io::ErrorKind)>,
}
impl DirectoryReader for InMemoryDirectoryReader {
    type Entries = std::vec::IntoIter<io::Result<PathBuf>>;
    /// Reads modelled entries or returns the configured directory-read failure.
    fn read_dir(&self, path: &Path) -> io::Result<Self::Entries> {
        if let Some(kind) = self.directory_read_failure(path) {
            return Err(io::Error::from(kind));
        }

        Ok(self.directory_entries(path))
    }
    /// Reports modelled directory metadata or the configured metadata failure.
    fn is_directory(&self, path: &Path) -> io::Result<bool> {
        if self.directory_metadata_failure(path) {
            let Some((_, kind)) = self.failure else {
                return Ok(self.directories.contains(path));
            };
            return Err(io::Error::from(kind));
        }

        Ok(self.directories.contains(path))
    }
    /// Reports modelled file metadata or the configured manifest-probe failure.
    fn is_file(&self, path: &Path) -> io::Result<bool> {
        if self.metadata_failure(FailureSite::CrateManifestMetadata, path)
            || self.metadata_failure(FailureSite::OptionalCrateManifestMetadata, path)
        {
            let Some((_, kind)) = self.failure else {
                return Ok(self.files.contains(path));
            };
            return Err(io::Error::from(kind));
        }

        Ok(self.files.contains(path))
    }
}

impl InMemoryDirectoryReader {
    /// Selects a configured directory-read failure for the requested path.
    fn directory_read_failure(&self, path: &Path) -> Option<io::ErrorKind> {
        self.failure.and_then(|(site, kind)| match site {
            FailureSite::WorkspaceReadDirectory if path == Path::new("workspace") => Some(kind),
            FailureSite::RecursiveDirectoryRead
                if path == Path::new(RECURSIVE_FAILURE_DIRECTORY) =>
            {
                Some(kind)
            }
            _ => None,
        })
    }
    /// Selects a configured directory-entry iterator failure for the requested path.
    fn directory_entry_failure(&self, path: &Path) -> Option<io::ErrorKind> {
        self.failure.and_then(|(site, kind)| match site {
            FailureSite::WorkspaceDirectoryEntry if path == Path::new("workspace") => Some(kind),
            FailureSite::RecursiveDirectoryEntry
                if path == Path::new(RECURSIVE_FAILURE_DIRECTORY) =>
            {
                Some(kind)
            }
            _ => None,
        })
    }
    /// Creates the modelled entry iterator, prefixing any configured entry failure.
    fn directory_entries(&self, path: &Path) -> <Self as DirectoryReader>::Entries {
        let mut entries = self.entries.get(path).map_or_else(Vec::new, |entries| {
            entries.iter().cloned().map(Ok).collect()
        });
        if let Some(kind) = self.directory_entry_failure(path) {
            entries.insert(0, Err(io::Error::from(kind)));
        }

        entries.into_iter()
    }

    /// Checks whether a required or optional directory metadata probe must fail.
    fn directory_metadata_failure(&self, path: &Path) -> bool {
        self.metadata_failure(FailureSite::CrateDirectoryMetadata, path)
            || self.optional_directory_metadata_failure(path)
    }

    /// Checks whether an optional feature-directory metadata probe must fail.
    fn optional_directory_metadata_failure(&self, path: &Path) -> bool {
        self.metadata_failure(FailureSite::OptionalTestsFeaturesMetadata, path)
            || self.metadata_failure(FailureSite::OptionalWorkspaceFeaturesMetadata, path)
    }

    /// Checks whether the configured metadata failure applies to a path.
    fn metadata_failure(&self, site: FailureSite, path: &Path) -> bool {
        let Some((configured_site, _)) = self.failure else {
            return false;
        };

        configured_site == site
            && match site {
                FailureSite::CrateDirectoryMetadata => path == Path::new("workspace/crate"),
                FailureSite::CrateManifestMetadata => {
                    path == Path::new("workspace/crate/Cargo.toml")
                }
                FailureSite::OptionalTestsFeaturesMetadata => {
                    path == Path::new("workspace/tests/features")
                }
                FailureSite::OptionalWorkspaceFeaturesMetadata => {
                    path == Path::new("workspace/features")
                }
                FailureSite::OptionalCrateManifestMetadata => {
                    path == Path::new("workspace/optional-crate/Cargo.toml")
                }
                FailureSite::WorkspaceReadDirectory
                | FailureSite::WorkspaceDirectoryEntry
                | FailureSite::RecursiveDirectoryRead
                | FailureSite::RecursiveDirectoryEntry => false,
            }
    }
}

/// Holds a model reader and the feature paths that successful discovery must return.
pub(crate) struct InMemoryWorkspace {
    /// Reader implementing the generated workspace tree and injected failure.
    pub(crate) reader: InMemoryDirectoryReader,
    /// Sorted feature paths expected from successful discovery.
    pub(crate) expected_features: Vec<PathBuf>,
}

/// Builds a bounded workspace tree with nested feature leaves and ordered entries.
pub(crate) fn in_memory_workspace(
    nested_feature_depths: &[u8],
    entry_order: &[u8],
    failure: Option<(FailureSite, io::ErrorKind)>,
) -> InMemoryWorkspace {
    let workspace = PathBuf::from("workspace");
    let crate_root = workspace.join("crate");
    let optional_crate = workspace.join("optional-crate");
    let feature_root = crate_root.join("tests/features");
    let mut entries = BTreeMap::new();
    let mut directories = BTreeSet::from([
        workspace.clone(),
        crate_root.clone(),
        optional_crate.clone(),
        crate_root.join("tests"),
        feature_root.clone(),
    ]);
    let files = BTreeSet::from([crate_root.join("Cargo.toml")]);
    let mut expected_features = Vec::new();

    entries.insert(workspace.clone(), vec![crate_root.clone(), optional_crate]);
    for (feature_index, depth) in nested_feature_depths.iter().enumerate() {
        let mut directory = feature_root.clone();
        for level in 0..*depth {
            let nested = directory.join(format!("nested-{feature_index}-{level}"));
            entries
                .entry(directory.clone())
                .or_default()
                .push(nested.clone());
            directories.insert(nested.clone());
            directory = nested;
        }
        let feature = directory.join(format!("feature-{feature_index}.feature"));
        entries.entry(directory).or_default().push(feature.clone());
        expected_features.push(feature);
    }

    for directory_entries in entries.values_mut() {
        order_entries(directory_entries, entry_order);
    }
    expected_features.sort();

    InMemoryWorkspace {
        reader: InMemoryDirectoryReader {
            entries,
            directories,
            files,
            failure,
        },
        expected_features,
    }
}

/// Applies generated ordering keys while preserving a deterministic path tie-breaker.
fn order_entries(entries: &mut [PathBuf], entry_order: &[u8]) {
    if entry_order.is_empty() {
        return;
    }

    let mut indexed_entries = entries.iter().cloned().enumerate().collect::<Vec<_>>();
    indexed_entries.sort_by_key(|(index, path)| {
        (
            entry_order.get(*index).copied().unwrap_or_default(),
            path.clone(),
        )
    });
    for (entry, (_, path)) in entries.iter_mut().zip(indexed_entries) {
        *entry = path;
    }
}
