//! Extractor for *tested living documentation* (`ExecPlan` 10.3.3 Milestone 7,
//! modelled on [`netsuke`](https://github.com/leynos/netsuke)).
//!
//! A user-facing document may carry fenced examples that the test suite can
//! execute, so the prose cannot silently rot. Each such example is introduced
//! by an HTML-comment marker that must immediately precede the fence
//! (ignoring blank lines):
//!
//! ```text
//! <!-- tested-example: scenarios-build-script -->
//! ```
//!
//! The invariants that keep the documentation honest:
//!
//! - a marker must be immediately followed by a fence (the loader errors when a marker is not
//!   followed by one);
//! - the fence must declare a language;
//! - identifiers must be non-empty and unique across the loaded documents;
//! - an **unmarked fence inside an enforced region** is a hard error, so the documentation cannot
//!   quietly acquire an untested example.
//!
//! Enforcement is deliberately **regional**, not document-wide:
//! `docs/users-guide.md` has dozens of fenced blocks and marking them all is a
//! separate sweep (queued as a follow-up roadmap item). The enforced set is
//! `(document, section-heading)` pairs; everything below each heading — until
//! the next heading of the same or higher level, or the end of the document —
//! is a region where every fence must be marked.

use std::{collections::HashSet, path::Path};

use eyre::{Context, ContextCompat, Result, bail};

/// One marked fenced example loaded from a user-facing document.
pub struct DocumentedExample {
    /// Stable identifier declared by the `tested-example` marker.
    pub id: ExampleId,
    /// Markdown fence language.
    pub language: FenceLanguage,
    /// Exact text inside the fence, including a trailing newline.
    pub body: String,
}

/// A bounded region of a document in which every fence must be marked.
pub struct EnforcedRegion {
    /// Repository-relative document path.
    pub document: DocumentPath,
    /// Heading text that opens the enforced region.
    pub section: SectionHeading,
}

/// A repository-relative Markdown document path.
#[derive(Clone, Copy)]
pub(super) struct DocumentPath(&'static str);

impl DocumentPath {
    fn as_str(self) -> &'static str { self.0 }
}

/// A Markdown heading that bounds an enforced document region.
#[derive(Clone, Copy)]
pub(super) struct SectionHeading(&'static str);

impl SectionHeading {
    fn as_str(self) -> &'static str { self.0 }
}

/// A `tested-example` marker identifier accepted by the document parser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ExampleId(String);

impl ExampleId {
    fn as_str(&self) -> &str { &self.0 }
}

/// The language label attached to a Markdown fenced code block.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct FenceLanguage(String);

impl FenceLanguage {
    pub(super) fn as_str(&self) -> &str { &self.0 }
}

/// Immutable boundaries and source for one enforced document region.
struct ScanRegion<'a> {
    lines: &'a [&'a str],
    start: usize,
    end: usize,
    document: DocumentPath,
}

/// State shared by every enforced-region scan in one document load.
#[derive(Default)]
struct ScanState {
    collected: Vec<DocumentedExample>,
    seen: HashSet<String>,
}

mod scanner;

use scanner::scan_region;

/// The regions currently under enforcement. Keep this list in sync with the
/// documents; the loaders below enforce exactly it.
fn enforced_regions() -> Vec<EnforcedRegion> {
    vec![
        EnforcedRegion {
            document: DocumentPath("docs/users-guide.md"),
            section: SectionHeading("Feature file rebuild invalidation"),
        },
        EnforcedRegion {
            document: DocumentPath("docs/users-guide.md"),
            section: SectionHeading("Importing `rstest-bdd`"),
        },
        EnforcedRegion {
            document: DocumentPath("docs/users-guide.md"),
            section: SectionHeading("Doc strings"),
        },
        EnforcedRegion {
            document: DocumentPath("docs/users-guide.md"),
            section: SectionHeading("Debugging data table errors"),
        },
    ]
}

/// Every marked example in the enforced documents, in document order.
///
/// # Errors
///
/// Returns an error when a document cannot be read, a marker is malformed, a
/// fence inside an enforced region is unmarked or unterminated, or an
/// identifier is duplicated or empty.
pub fn load_documented_examples() -> Result<Vec<DocumentedExample>> {
    let mut state = ScanState::default();
    for region in enforced_regions() {
        let document = document_path(region.document);
        let text = std::fs::read_to_string(&document)
            .wrap_err_with(|| format!("cannot read enforced document {}", document.display()))?;
        let lines: Vec<&str> = text.lines().collect();
        let (region_start, region_end) = find_region_bounds(&lines, region.section)
            .wrap_err_with(|| format!("in enforced document {}", region.document.as_str()))?;
        let region = ScanRegion {
            lines: &lines,
            start: region_start,
            end: region_end,
            document: region.document,
        };
        scan_region(&region, &mut state)
            .wrap_err_with(|| format!("in enforced document {}", region.document.as_str()))?;
    }
    Ok(state.collected)
}

/// Load the documented example identified by `id`.
///
/// # Errors
///
/// Returns an error when the documents are invalid or `id` is absent.
pub fn documented_example(id: &str) -> Result<DocumentedExample> {
    let examples = load_documented_examples()?;
    examples
        .into_iter()
        .find(|example| example.id.as_str() == id)
        .wrap_err_with(|| {
            "no tested-example marker named `{id}` is loaded; the enforced documents may not yet carry it"
        })
}

/// Resolve a repository-relative document path from the test crate root.
fn document_path(relative: DocumentPath) -> std::path::PathBuf {
    let crate_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let Some(workspace_root) = crate_root.parent().and_then(Path::parent) else {
        panic!("crate root is two levels under the workspace root");
    };
    workspace_root.join(relative.as_str())
}

/// Index range of the region opened by `section`: from its heading line
/// (inclusive) to the next heading of the same or higher level (exclusive),
/// or the end of the document.
fn find_region_bounds(lines: &[&str], section: SectionHeading) -> Result<(usize, usize)> {
    // Level of a line, when it is a heading at 1..=6 hash depth.
    fn heading_level(line: &str) -> Option<usize> {
        let trimmed = line.trim();
        let level = trimmed.chars().take_while(|c| *c == '#').count();
        (level != 0 && level <= 6).then_some(level)
    }
    fn heading_text(line: &str) -> &str { line.trim().trim_start_matches('#').trim() }

    // Headings are scanned outside fenced code only. A fenced block may carry
    // lines that start with `#` at column zero — Rustdoc-style hidden lines, a
    // `#[derive(...)]` attribute, a shell comment — and reading one as a
    // heading would end the region early, truncating the very example the
    // region exists to test. The opening fence's delimiter and length are
    // tracked too, so a shorter fence line nested inside a longer block cannot
    // be mistaken for its close.
    let mut headings: Vec<(usize, usize)> = Vec::new();
    let mut open_fence: Option<(char, usize)> = None;
    for (idx, line) in lines.iter().enumerate() {
        if let Some((delimiter, length)) = open_fence {
            open_fence =
                (!is_closing_fence(line, delimiter, length)).then_some((delimiter, length));
            continue;
        }
        if let Some(delimiter) = fence_delimiter(line) {
            open_fence = Some(delimiter);
            continue;
        }
        headings.extend(heading_level(line).map(|level| (idx, level)));
    }
    let (start, start_level) = headings
        .iter()
        .copied()
        .find(|(idx, _)| {
            lines
                .get(*idx)
                .is_some_and(|line| heading_text(line) == section.as_str())
        })
        .wrap_err_with(|| format!("document has no `{}` heading to enforce", section.as_str()))?;
    // The boundary is the next heading of the same or higher level, whatever
    // its text.
    let end = headings
        .iter()
        .skip_while(|(idx, _)| *idx <= start)
        .find(|(_, level)| *level <= start_level)
        .map_or(lines.len(), |(idx, _)| *idx);
    Ok((start, end))
}

/// Whether a line opens a Markdown fence (up to three spaces, then three or
/// more backticks or tildes).
fn is_fence(line: &str) -> bool { fence_delimiter(line).is_some() }

/// Return a Markdown fence's delimiter character and run length.
fn fence_delimiter(line: &str) -> Option<(char, usize)> {
    let indentation = line
        .chars()
        .take_while(|character| *character == ' ')
        .count();
    if indentation > 3 {
        return None;
    }
    let trimmed = line.get(indentation..)?;
    let delimiter = trimmed.chars().next()?;
    if !matches!(delimiter, '`' | '~') {
        return None;
    }
    let length = trimmed
        .chars()
        .take_while(|character| *character == delimiter)
        .count();
    (length >= 3).then_some((delimiter, length))
}

/// Parse the identifier out of a `<!-- tested-example: ID -->` marker line.
fn extract_marker_id(line: &str) -> Option<ExampleId> {
    let line = line.trim();
    if !line.starts_with("<!-- tested-example:") {
        return None;
    }
    let (_, rest) = line.split_once("<!-- tested-example:")?;
    let rest = rest.strip_suffix("-->")?.trim();
    (!rest.is_empty()).then(|| ExampleId(rest.to_owned()))
}

/// Parse one marked fenced block starting at `fence_idx`, returning the
/// example and how many lines it consumed (fence, body, closing fence).
fn parse_fenced_example(
    lines: &[&str],
    fence_idx: usize,
    end: usize,
    id: ExampleId,
) -> Result<(DocumentedExample, usize)> {
    let opening = lines
        .get(fence_idx)
        .filter(|_| fence_idx < end)
        .ok_or_else(|| eyre::eyre!("tested-example `{}` fence line is missing", id.as_str()))?;
    let (opening_delimiter, opening_length) = fence_delimiter(opening)
        .ok_or_else(|| eyre::eyre!("tested-example `{}` fence line is invalid", id.as_str()))?;
    let opening = opening.trim_start_matches(' ');
    let language = opening
        .char_indices()
        .nth(opening_length)
        .map_or("", |(index, _)| opening.get(index..).unwrap_or_default())
        .trim()
        .to_owned();
    if language.is_empty() {
        bail!(
            "tested-example `{}` fence declares no language",
            id.as_str()
        );
    }
    let mut body_lines = Vec::new();
    let mut cursor = fence_idx + 1;
    while cursor < end {
        let Some(line) = lines.get(cursor) else {
            bail!("tested-example `{}` fence is unterminated", id.as_str());
        };
        if is_closing_fence(line, opening_delimiter, opening_length) {
            break;
        }
        body_lines.push(*line);
        cursor += 1;
    }
    if cursor == end {
        bail!("tested-example `{}` fence is unterminated", id.as_str());
    }
    let mut body = body_lines.join("\n");
    body.push('\n');
    Ok((
        DocumentedExample {
            id,
            language: FenceLanguage(language),
            body,
        },
        cursor - fence_idx + 1,
    ))
}

/// Whether `line` closes a fence opened with `delimiter` and `minimum_length`.
fn is_closing_fence(line: &str, delimiter: char, minimum_length: usize) -> bool {
    let Some((closing_delimiter, length)) = fence_delimiter(line) else {
        return false;
    };
    if closing_delimiter != delimiter || length < minimum_length {
        return false;
    }
    let indentation = line
        .chars()
        .take_while(|character| *character == ' ')
        .count();
    line.get(indentation + length..)
        .is_some_and(|remainder| remainder.trim().is_empty())
}

#[cfg(test)]
mod tests;
