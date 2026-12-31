//! Which Cargo target directory the trybuild run stages into and inspects.
//!
//! Kept apart from the staging code itself because the question is about
//! Cargo's layout, and that layout is explicitly not a stable interface. It has
//! already changed once under this module: Cargo 1.100.0 moved every compiled
//! unit, integration-test executables included, out of `<profile>/deps` into
//! `<profile>/build/<pkg>/<hash>/out`.

use std::sync::OnceLock;

use camino::{Utf8Path, Utf8PathBuf};
use cargo_metadata::MetadataCommand;
use rstest_bdd_harness::binary_test_support::target_directory_of;

/// Resolve the Cargo target directory shared by trybuild staging and inspection.
///
/// The running integration-test executable is compiled beneath Cargo's
/// effective target root, including a `--target-dir` selected by `cargo
/// llvm-cov`. Prefer that path over `cargo metadata`: metadata does not receive
/// a caller's command-line target-directory override.
pub(crate) fn trybuild_target_directory(workspace_root: &Utf8Path) -> Utf8PathBuf {
    static TARGET_DIRECTORY: OnceLock<Utf8PathBuf> = OnceLock::new();
    TARGET_DIRECTORY
        .get_or_init(|| {
            target_directory_from_running_test_executable()
                .unwrap_or_else(|| metadata_target_directory(workspace_root))
        })
        .clone()
}

/// Resolve the physical target root a wrapper's target link points at.
///
/// A Cargo wrapper may leave the workspace `target` as a symbolic link or
/// junction to a cache directory. Cargo then reports the physical path through
/// `CARGO_MANIFEST_DIR` inside a generated crate, while metadata still names
/// the lexical target directory. Resolving the lexical target directory once
/// gives the physical root the nested diagnostics name. An absent root is
/// left lexical; an unreadable or unencodable root returns an error to the
/// runner boundary rather than hiding an environment failure.
pub(crate) fn effective_target_root(target_directory: &Utf8Path) -> std::io::Result<Utf8PathBuf> {
    let path = match std::fs::canonicalize(target_directory.as_std_path()) {
        Ok(path) => path,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(target_directory.to_owned());
        }
        Err(error) => return Err(error),
    };
    Utf8PathBuf::from_path_buf(path)
        .map(strip_verbatim_prefix)
        .map_err(|path| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("target root is not valid UTF-8: {}", path.display()),
            )
        })
}

/// Remove the Windows verbatim path prefix a canonical path carries.
///
/// Cargo reports `CARGO_MANIFEST_DIR` without the `\\?\` prefix, so keeping
/// it would stop the physical root from matching the diagnostics it names.
#[cfg(windows)]
fn strip_verbatim_prefix(path: Utf8PathBuf) -> Utf8PathBuf {
    path.as_str().strip_prefix(r"\\?\UNC\").map_or_else(
        || {
            path.as_str()
                .strip_prefix(r"\\?\")
                .map_or_else(|| path.clone(), Utf8PathBuf::from)
        },
        |rest| Utf8PathBuf::from(format!(r"\\{rest}")),
    )
}

/// Leave a canonical Unix path unchanged.
#[cfg(not(windows))]
fn strip_verbatim_prefix(path: Utf8PathBuf) -> Utf8PathBuf { path }

/// Extract Cargo's target root from an integration-test executable path. Its
/// callers must use the returned root for both staged inputs and inspection
/// artefacts.
///
/// Found by its `CACHEDIR.TAG`, not by assuming the executable sits in `deps`:
/// Cargo 1.100.0 moved integration tests to `<profile>/build/<pkg>/<hash>/out`,
/// and the old form then returned `None`, so the metadata fallback silently
/// redirected staging to a tree excluding `llvm-cov`'s `--target-dir`.
fn target_directory_from_test_executable(executable: &Utf8Path) -> Option<Utf8PathBuf> {
    let root = target_directory_of(executable.as_std_path())?;
    Utf8PathBuf::from_path_buf(root).ok()
}

fn target_directory_from_running_test_executable() -> Option<Utf8PathBuf> {
    let executable = Utf8PathBuf::from_path_buf(std::env::current_exe().ok()?).ok()?;
    target_directory_from_test_executable(executable.as_path())
}

fn metadata_target_directory(workspace_root: &Utf8Path) -> Utf8PathBuf {
    match metadata_command(workspace_root).exec() {
        Ok(metadata) => metadata.target_directory,
        Err(error) => {
            // This fallback is only for environments where neither the test
            // executable layout nor Cargo metadata is available, such as a
            // sandbox without a reachable manifest.
            let fallback = workspace_root.join("target");
            tracing::warn!(
                workspace_root = %workspace_root, error = %error,
                "trybuild target-directory fallback to `{fallback}` because cargo metadata failed: {error}"
            );
            fallback
        }
    }
}

/// Build the `cargo metadata` query that resolves the workspace target root.
///
/// Only the target directory is read, so dependency resolution is pure cost
/// here: `--no-deps` keeps the query from building a resolve graph, and
/// offline mode keeps it from reaching the network to do so.
fn metadata_command(workspace_root: &Utf8Path) -> MetadataCommand {
    let mut command = MetadataCommand::new();
    command
        .current_dir(workspace_root)
        .no_deps()
        .env("CARGO_NET_OFFLINE", "true");
    command
}

#[cfg(test)]
#[path = "target_root/tests.rs"]
mod tests;
