//! Feature-tree walking and copying for trybuild staging.

use std::{io, path::Path as StdPath};

use camino::{Utf8Path, Utf8PathBuf};
use cap_std::fs::Dir;

use crate::text_io::read_normalized_fixture;

/// Write each `(relative, contents)` pair under `destination_root`.
pub(super) fn write_feature_files(
    root: &Dir,
    destination_root: &StdPath,
    features: &[(String, String)],
) -> io::Result<()> {
    let destination_root =
        Utf8PathBuf::from_path_buf(destination_root.to_path_buf()).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "destination_root must be valid UTF-8",
            )
        })?;

    for (relative, contents) in features {
        let path = destination_root.join(relative);
        if let Some(parent) = path.parent() {
            root.create_dir_all(parent.as_std_path())?;
        }
        root.write(path.as_std_path(), contents.as_bytes())?;
    }

    Ok(())
}

/// Remove a staged directory, treating an absent one as already clean.
pub(super) fn remove_dir_if_exists(root: &Dir, path: &Utf8Path) -> io::Result<()> {
    match root.remove_dir_all(path.as_std_path()) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// Collect every `.feature` file under `dir` as `(relative path, contents)`.
///
/// Contents are folded from CRLF to LF so a Windows checkout stages the same
/// bytes as the committed LF fixture, keeping parser diagnostics and snapshots
/// platform-independent.
pub(super) fn collect_feature_files(
    dir: &Dir,
    current: &Utf8Path,
    features: &mut Vec<(String, String)>,
) -> io::Result<()> {
    let is_root = current == Utf8Path::new(".");
    for entry in dir.read_dir(current.as_std_path())? {
        let entry = entry?;
        let file_name = entry
            .file_name()
            .to_str()
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("not valid UTF-8: {}", entry.file_name().display()),
                )
            })?
            .to_owned();
        let relative = if is_root {
            Utf8PathBuf::from(file_name.as_str())
        } else {
            current.join(file_name.as_str())
        };

        if entry.file_type()?.is_dir() {
            collect_feature_files(dir, relative.as_path(), features)?;
            continue;
        }

        if !file_name.ends_with(".feature") {
            continue;
        }

        let contents = read_normalized_fixture(dir, &relative)?;
        features.push((relative.to_string(), contents));
    }

    Ok(())
}
