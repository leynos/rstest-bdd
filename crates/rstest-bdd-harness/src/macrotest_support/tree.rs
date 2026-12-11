//! The prepared trybuild tree shared by the harness crates' compile tests.
//!
//! [`TrybuildTree`] resolves the shared trybuild root, a family's input hash,
//! and the optional sibling target whose artefacts the family's stamp also
//! vouches for. It lives here rather than in the parent module so both files
//! stay inside the repository's per-file budget.

use std::{
    error::Error,
    ffi::OsStr,
    io,
    path::{Path, PathBuf},
};

use super::{trybuild_crate_root, trybuild_target_root};
use crate::nested_cargo::{self, Preparation, PreparationSummary};

/// The sibling target named by `name`, resolved beside `target_root`.
///
/// The rule lives here rather than in each caller so the artefact directory a
/// stamp vouches for and the directory a timed case compiles into cannot
/// drift apart.
fn sibling_of(target_root: &Path, name: &str) -> io::Result<PathBuf> {
    target_root
        .parent()
        .map(|parent| parent.join(name))
        .ok_or_else(|| {
            io::Error::other(format!(
                concat!(
                    "the trybuild target root {} has no parent to place the sibling target ",
                    "`{}` beside",
                ),
                target_root.display(),
                name,
            ))
        })
}

/// One harness crate's trybuild build tree, prepared before its timed cases.
///
/// The timed `macro_compile` cases in the Tokio and GPUI harness crates, and
/// the server crate's compile test, each drive `trybuild` against their own
/// generated crate. On a cold target directory that run compiles the crate's
/// whole dependency closure inside the test's own deadline, which is the
/// failure mode issue 910 records. A named preparation test compiles one
/// compile-pass fixture into the same tree first, and the timed case gates on
/// the stamp it writes.
///
/// All three crates build into the *same* `<target>/tests/trybuild` directory,
/// because `trybuild` derives it from the workspace target root rather than
/// from the generated crate. Each therefore stamps that shared directory under
/// its own family name, so warming one tree also warms the next crate's
/// dependencies without letting one crate's stamp vouch for another's.
///
/// A family whose timed cases also compile into a target of their own beside
/// the shared root can name it with
/// [`TrybuildTree::vouching_for_sibling_target`]. The family's stamp then
/// records that target's outputs, so the gate refuses admission after an
/// eviction instead of letting a timed assertion rebuild the graph inside its
/// deadline. The sibling is outside the shared root, so naming it does not
/// involve a sibling family's tree in this family's stamp.
pub struct TrybuildTree {
    /// Directory holding the crate whose trybuild tree is prepared.
    crate_root: PathBuf,
    /// Subdirectory of the shared trybuild root holding the generated crate.
    target_subdir: String,
    /// Stable kebab-case family name used in the stamp file name and logs.
    family: String,
    /// Label for the feature selection the generated crate is built with.
    variant: String,
    /// Name of a target beside the shared trybuild root that this family's
    /// stamp also vouches for, when its timed cases build into one.
    sibling_target: Option<String>,
}

impl TrybuildTree {
    /// Describe the trybuild tree belonging to `crate_root`.
    ///
    /// `family` must be distinct per crate: the tree the stamp protects is
    /// shared, but what each crate's generated manifest compiles is not.
    /// `variant` records the feature selection this crate's test binary was
    /// built with, because `trybuild` propagates the binary's enabled features
    /// to the generated crate and a different selection is a different graph.
    #[must_use]
    pub fn new(
        crate_root: &Path,
        target_subdir: impl Into<String>,
        family: impl Into<String>,
        variant: impl Into<String>,
    ) -> Self {
        Self {
            crate_root: crate_root.to_path_buf(),
            target_subdir: target_subdir.into(),
            family: family.into(),
            variant: variant.into(),
            sibling_target: None,
        }
    }

    /// Also vouch for a target directory beside the shared trybuild root.
    ///
    /// `name` is resolved against the shared trybuild root's parent, so
    /// `"generated-check"` names `<target>/tests/generated-check`. The
    /// directory is deliberately outside the shared root: a sibling family
    /// stamps that tree, and writing this family's check units into it would
    /// invalidate the sibling's stamp. It is also outside the workspace
    /// target, so the nested-rebuild suite's `cargo clean -p` cannot evict it.
    ///
    /// Naming the directory adds it to the preparation's `artefacts` list,
    /// which is what makes the family's stamp refuse admission after an
    /// eviction: a valid stamp alone would otherwise admit the timed case,
    /// which would then rebuild the graph inside its own deadline. Preparing
    /// the family records the target's outputs, and the unconditional
    /// preparation runs its closure again when they are gone.
    #[must_use]
    pub fn vouching_for_sibling_target(mut self, name: impl Into<String>) -> Self {
        self.sibling_target = Some(name.into());
        self
    }

    /// The sibling target directory this family's stamp also vouches for.
    ///
    /// # Errors
    ///
    /// Returns the `cargo metadata` error when the manifest cannot be
    /// resolved, and an error when the shared trybuild root has no parent.
    pub fn sibling_target_root(&self) -> Result<Option<PathBuf>, Box<dyn Error>> {
        let Some(name) = self.sibling_target.as_deref() else {
            return Ok(None);
        };
        let target_root = trybuild_target_root(&self.manifest_path())?;
        Ok(Some(sibling_of(&target_root, name)?))
    }

    /// Prepare the tree unconditionally, for the named preparation test.
    ///
    /// Still idempotent: a warm tree costs the toolchain probes and the stamp
    /// and artefact checks, and no build. This is the entry point
    /// `make prepare-nested-fixtures` reaches, which runs under nextest where
    /// [`Self::ensure_prepared`] would otherwise fail fast.
    ///
    /// The guard against a `trybuild=` fixture filter belongs in the closure,
    /// not here: a filtered assertion over an already-prepared tree must keep
    /// working, and that path returns at the stamp without calling the closure.
    /// [`super::reject_trybuild_filter`] documents the requirement.
    ///
    /// # Errors
    ///
    /// Returns the closure's error when the probe compile fails, the I/O error
    /// when the stamp cannot be read or written, and a metadata error when the
    /// shared trybuild root cannot be resolved.
    pub fn prepare_now<F>(&self, prepare: F) -> io::Result<()>
    where
        F: FnOnce() -> io::Result<PreparationSummary>,
    {
        nested_cargo::prepare_now(&self.preparation()?, prepare)
    }

    /// Ensure the tree is prepared, failing fast under nextest when it is not.
    ///
    /// As [`Self::prepare_now`], the filter guard belongs in the closure.
    ///
    /// The runner decision is resolved here, at the boundary that is itself
    /// test support, rather than inside the nested gate: the gate takes it as a
    /// parameter so its behaviour is never a property of the ambient process.
    ///
    /// # Errors
    ///
    /// Returns a [`io::ErrorKind::NotFound`] error naming the preparation
    /// command when the stamp is missing or stale under nextest, the closure's
    /// error when lazy preparation under plain `cargo test` fails, and the
    /// stamp I/O error when it cannot be written.
    pub fn ensure_prepared<F>(&self, prepare: F) -> io::Result<()>
    where
        F: FnOnce() -> io::Result<PreparationSummary>,
    {
        nested_cargo::ensure_prepared_building(
            &self.preparation()?,
            nested_cargo::running_under_nextest(),
            prepare,
        )
        .map(|_outcome| ())
    }

    /// The generated crate's directory under the shared trybuild root.
    ///
    /// Callers resolve support files (`.feature` inputs) against this path
    /// before preparing, because `trybuild` reads them from there.
    ///
    /// # Errors
    ///
    /// Returns the `cargo metadata` error when the manifest cannot be resolved.
    pub fn generated_crate_root(&self) -> Result<PathBuf, Box<dyn Error>> {
        trybuild_crate_root(&self.manifest_path(), &self.target_subdir)
    }

    /// The manifest of the crate whose trybuild tree this is.
    fn manifest_path(&self) -> PathBuf { self.crate_root.join("Cargo.toml") }

    /// Describe the family this tree belongs to.
    fn preparation(&self) -> io::Result<Preparation> {
        let manifest_path = self.manifest_path();
        let target_root = trybuild_target_root(&manifest_path).map_err(|error| {
            io::Error::other(format!(
                "resolving the trybuild target root for {}: {error}",
                manifest_path.display()
            ))
        })?;
        // The nested build runs in the generated crate, not in the stamped
        // root: `trybuild` invokes Cargo inside `<target>/tests/trybuild/<pkg>`,
        // so that is the directory whose `CARGO_HOME` and relative `RUSTC` the
        // child resolves. Recording the stamped root here would have the
        // identity probe resolve them against a directory the build never
        // uses.
        let working_directory = self.generated_crate_root().map_err(|error| {
            io::Error::other(format!(
                "resolving the generated crate root for {}: {error}",
                manifest_path.display()
            ))
        })?;
        let artefacts = self.artefact_directories(&target_root)?;
        let mut preparation = Preparation::for_fixture(
            nested_cargo::Sources::new(
                self.family.clone(),
                self.variant.clone(),
                nested_cargo::input_hash(&self.inputs(&working_directory)?)?,
            ),
            nested_cargo::Directories::new(target_root, working_directory),
        )?;
        preparation.artefacts = artefacts;
        Ok(preparation)
    }

    /// The artefact directories this family's stamp vouches for.
    ///
    /// The shared trybuild root is always first; a configured sibling target
    /// follows it. Both are target roots, so the recording walk discovers the
    /// profiles beneath each: one list covers the build-mode units the probes
    /// leave and the check-mode units this family's own cases leave.
    fn artefact_directories(&self, target_root: &Path) -> io::Result<Vec<PathBuf>> {
        let mut directories = vec![target_root.to_path_buf()];
        if let Some(name) = self.sibling_target.as_deref() {
            directories.push(sibling_of(target_root, name)?);
        }
        Ok(directories)
    }

    /// The inputs whose change invalidates the prepared tree.
    ///
    /// The generated crate is built inside the workspace, so its dependency
    /// graph comes from the workspace manifest and lockfile, the workspace
    /// crates it depends on, any vendored path dependencies, and the
    /// workspace's Cargo configuration — Cargo discovers the latter by walking
    /// up from the generated crate, so a profile or linker change rebuilds
    /// dependency artefacts without touching a source. Missing optional roots
    /// are skipped rather than treated as an error, and `input_hash` skips
    /// every `target` directory, so build output never invalidates its own
    /// stamp.
    ///
    /// `working_directory` is the generated crate, which is where the nested
    /// build actually runs, and it is passed to configuration discovery rather
    /// than the workspace root for one reason: a relative `CARGO_HOME` is
    /// interpreted against the command's directory. Cargo would read
    /// `generated-crate/cargo-home`, while discovery rooted at the workspace
    /// would name `workspace/cargo-home` — a different tree, whose
    /// configuration changes would then leave the fingerprint untouched. The
    /// generated crate lives under `target/`, which `input_hash` skips, so its
    /// own `CARGO_HOME` cannot be covered indirectly either.
    ///
    /// # Errors
    ///
    /// Returns the error when a Cargo configuration path exists but cannot be
    /// inspected, so an unreadable configuration refuses the preparation
    /// instead of silently leaving it out of the input hash.
    fn inputs(&self, working_directory: &Path) -> io::Result<Vec<PathBuf>> {
        self.inputs_from(working_directory, std::env::var_os("CARGO_HOME").as_deref())
    }

    /// [`Self::inputs`] with `CARGO_HOME` supplied rather than read.
    ///
    /// The value is the variable's contents, not a resolved directory — a
    /// relative one is still re-rooted against `working_directory`. It exists
    /// so the rule can be exercised without a case setting process-wide state
    /// that every other thread in this binary would then read.
    fn inputs_from(
        &self,
        working_directory: &Path,
        cargo_home: Option<&OsStr>,
    ) -> io::Result<Vec<PathBuf>> {
        let Some(workspace_root) = self
            .crate_root
            .parent()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
        else {
            return Ok(vec![self.crate_root.clone()]);
        };
        let mut roots: Vec<PathBuf> = ["Cargo.toml", "Cargo.lock", "crates", "vendor"]
            .into_iter()
            .map(|entry| workspace_root.join(entry))
            .filter(|path| path.exists())
            .collect();
        roots.extend(nested_cargo::cargo_config_inputs_from_with(
            &workspace_root,
            working_directory,
            cargo_home,
        )?);
        Ok(roots)
    }

    /// The fingerprint a stamp for this tree is judged by.
    ///
    /// Exposed to this module's tests so the configuration inputs can be
    /// exercised through the hash that actually decides invalidation, not
    /// merely by asserting which paths discovery reported.
    ///
    /// # Errors
    ///
    /// As [`Self::inputs`].
    #[cfg(test)]
    fn fingerprint_from(
        &self,
        working_directory: &Path,
        cargo_home: Option<&OsStr>,
    ) -> io::Result<String> {
        nested_cargo::input_hash(&self.inputs_from(working_directory, cargo_home)?)
    }

    /// A family over this tree's scratch directories, built for a test.
    ///
    /// [`Self::preparation`] resolves the real target root through
    /// `cargo metadata`, which needs a manifest Cargo can load. A regression
    /// about what the fingerprint covers does not need that — it needs the
    /// same directories and the same discovery — so this names the generated
    /// crate directly and builds the family around it.
    ///
    /// # Errors
    ///
    /// As [`nested_cargo::Preparation::for_fixture`], plus the probe's own
    /// error when the fingerprint cannot be composed.
    #[cfg(test)]
    fn scratch_preparation(
        &self,
        working_directory: &Path,
        cargo_home: Option<&OsStr>,
    ) -> io::Result<nested_cargo::Preparation> {
        let inputs = self.fingerprint_from(working_directory, cargo_home)?;
        nested_cargo::Preparation::for_fixture(
            nested_cargo::Sources::new(self.family.clone(), self.variant.clone(), inputs),
            nested_cargo::Directories::new(
                working_directory.to_path_buf(),
                working_directory.to_path_buf(),
            ),
        )
    }
}

#[cfg(test)]
mod eviction_tests;
#[cfg(test)]
mod tests;
