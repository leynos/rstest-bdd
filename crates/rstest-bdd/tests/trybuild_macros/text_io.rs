//! Fixture-reading utilities shared by trybuild tests and helper unit tests.

use std::io;

use camino::Utf8Path;
use cap_std::fs::Dir;

/// Read a text fixture, normalizing CRLF line endings to LF.
///
/// Trybuild compares normalized LF output against committed LF snapshots, and
/// the pinned Gherkin parser counts a `\r` into parse-error columns, so a
/// Windows checkout that converts tracked LF fixtures to CRLF would change the
/// diagnostic text otherwise. Folding CRLF back to LF before the parser or
/// snapshot comparison sees the fixture keeps the expected output identical on
/// every platform. A lone `\r` is left untouched because it is not a Windows
/// checkout product and converting it would misreport malformed input.
pub(crate) fn normalize_line_endings(text: String) -> String {
    if text.contains("\r\n") {
        text.replace("\r\n", "\n")
    } else {
        text
    }
}

/// Read a UTF-8 fixture and fold CRLF line endings to LF.
pub(crate) fn read_normalized_fixture(dir: &Dir, path: &Utf8Path) -> io::Result<String> {
    Ok(normalize_line_endings(
        dir.read_to_string(path.as_std_path())?,
    ))
}
