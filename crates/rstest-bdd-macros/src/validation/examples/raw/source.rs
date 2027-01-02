//! Line classification and closed-`DocString` tracking for raw Examples text.
//!
//! The fallback validator in the parent module must see Gherkin section
//! headings and table rows without mistaking `DocString` content or comments
//! for syntax. This module owns that view of the raw source.

/// The raw feature text a parser attempt started from.
#[derive(Clone, Copy)]
pub(super) struct SourceText<'a>(&'a str);

impl<'a> SourceText<'a> {
    /// Create a view over the raw feature text.
    pub(super) fn new(text: &'a str) -> Self { Self(text) }

    /// Return a slice of the source for a parser-reported byte range.
    ///
    /// `gherkin` appends a line terminator before parsing a source that lacks
    /// one, so a span ending at the final table can lie one byte past the raw
    /// text. Clamp the end to the source length so that final table is still
    /// validated instead of skipped.
    pub(super) fn slice(self, start: usize, end: usize) -> Option<&'a str> {
        let clamped_end = end.min(self.0.len());
        self.0.get(start..clamped_end)
    }

    /// The source split into lines with their original terminator removed.
    pub(super) fn lines(self) -> std::str::Lines<'a> { self.0.lines() }

    /// Convert a byte offset in the source to a one-based line number.
    pub(super) fn line_number_at(self, offset: usize) -> usize {
        self.0.get(..offset).map_or(1, |prefix| {
            prefix.bytes().filter(|byte| *byte == b'\n').count() + 1
        })
    }
}

/// A source line with leading indentation removed.
#[derive(Clone, Copy)]
pub(super) struct LineText<'a>(&'a str);

impl<'a> LineText<'a> {
    /// Trim the indentation from a raw source line.
    pub(super) fn new(raw: &'a str) -> Self { Self(raw.trim_start_matches([' ', '\t'])) }

    /// The indentation-trimmed text.
    pub(super) fn as_str(self) -> &'a str { self.0 }

    /// Whether the line is blank or a Gherkin comment.
    pub(super) fn is_blank_or_comment(self) -> bool { self.0.is_empty() || self.0.starts_with('#') }

    /// Whether the line begins a table row.
    pub(super) fn is_table_row(self) -> bool { self.0.starts_with('|') }

    /// Whether the line opens a scenario that may own Examples blocks.
    fn is_scenario_heading(self) -> bool {
        [
            "Scenario Outline:",
            "Scenario Template:",
            "Scenario:",
            "Example:",
        ]
        .iter()
        .any(|keyword| self.0.starts_with(keyword))
    }

    /// Whether the line starts a section that cannot own an Examples block.
    fn is_non_scenario_section(self) -> bool {
        [
            "Feature:",
            "Business Need:",
            "Ability:",
            "Rule:",
            "Background:",
        ]
        .iter()
        .any(|keyword| self.0.starts_with(keyword))
    }

    /// Whether the line is an English Examples heading.
    fn is_examples_heading(self) -> bool {
        self.0.starts_with("Examples:") || self.0.starts_with("Scenarios:")
    }

    /// Classify the Examples-relevant section the line opens, if any.
    pub(super) fn heading(self) -> LineHeading {
        if self.is_scenario_heading() {
            LineHeading::Scenario
        } else if self.is_non_scenario_section() {
            LineHeading::NonScenario
        } else if self.is_examples_heading() {
            LineHeading::Examples
        } else {
            LineHeading::Other
        }
    }

    /// Whether the line begins a Gherkin section that ends a tableless block.
    pub(super) fn is_section_boundary(self) -> bool { self.heading() != LineHeading::Other }

    /// The `DocString` fence that begins on this line, if any.
    fn docstring_fence(self) -> Option<DocStringFence> {
        if self.0.starts_with("\"\"\"") {
            Some(DocStringFence::TripleQuote)
        } else if self.0.starts_with("```") {
            Some(DocStringFence::Backticks)
        } else {
            None
        }
    }
}

/// The section kind a trimmed source line opens.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LineHeading {
    /// A scenario heading that may own Examples blocks.
    Scenario,
    /// A section that cannot own Examples blocks.
    NonScenario,
    /// An English Examples heading.
    Examples,
    /// Any other line.
    Other,
}

/// The fence that delimits one floating `DocString` style.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DocStringFence {
    /// A triple-quote fence.
    TripleQuote,
    /// A backtick code fence.
    Backticks,
}

impl DocStringFence {
    /// The delimiter text for this fence.
    fn token(self) -> &'static str {
        match self {
            Self::TripleQuote => "\"\"\"",
            Self::Backticks => "```",
        }
    }

    /// Whether `line` is a closing fence that the parser would accept.
    ///
    /// Mirrors the `gherkin` grammar's `nl_eof`: after the fence token the
    /// rest of the line may be spaces or tabs, optionally followed by a
    /// `#` comment to the end of the line, or the line terminator itself. A
    /// token followed by other text (`x = """y"""`, `"""y"""z`) is content to
    /// the parser, not a closing fence.
    fn closes(self, line: &str) -> bool {
        let token = self.token();
        let Some(rest) = line.strip_prefix(token) else {
            return false;
        };
        let rest = rest.trim_start_matches([' ', '\t']);
        rest.is_empty() || rest.starts_with('#')
    }
}

/// Raw feature lines together with their closed-`DocString` visibility.
pub(super) struct RawSource<'a> {
    /// Indentation-trimmed source lines.
    lines: Vec<LineText<'a>>,
    /// Whether each line lies outside a closed `DocString`.
    visible: Vec<bool>,
}

impl<'a> RawSource<'a> {
    /// Split the source and mark lines covered by closed `DocStrings`.
    pub(super) fn new(text: SourceText<'a>) -> Self {
        let lines: Vec<LineText<'a>> = text.lines().map(LineText::new).collect();
        let visible = lines_outside_closed_docstrings(&lines);
        Self { lines, visible }
    }

    /// Whether the source line at `index` lies outside a closed `DocString`.
    pub(super) fn is_visible(&self, index: usize) -> bool {
        self.visible.get(index).copied().unwrap_or(false)
    }

    /// The indentation-trimmed source lines.
    pub(super) fn lines(&self) -> &[LineText<'a>] { &self.lines }

    /// Visible, non-blank, non-comment lines with their indices.
    fn content_lines(&self) -> impl Iterator<Item = (usize, LineText<'a>)> + '_ {
        self.lines
            .iter()
            .copied()
            .enumerate()
            .filter(|(index, line)| self.is_visible(*index) && !line.is_blank_or_comment())
    }

    /// Every Examples heading that sits inside a scenario and outside closed
    /// `DocStrings`.
    pub(super) fn examples_headings(&self) -> Vec<usize> {
        let mut in_scenario = false;
        let mut headings = Vec::new();
        for (index, line) in self.content_lines() {
            match line.heading() {
                LineHeading::Scenario => in_scenario = true,
                LineHeading::NonScenario => in_scenario = false,
                LineHeading::Examples if in_scenario => headings.push(index),
                LineHeading::Examples | LineHeading::Other => {}
            }
        }
        headings
    }
}

/// Mark lines covered by closed `DocStrings` as invisible to the fallback.
///
/// A `DocString` can contain `Examples:`-shaped text and table-like lines,
/// which are content rather than syntax and must not substantiate a width
/// diagnostic. An unclosed delimiter is not a substantiated `DocString`, so its
/// line stays visible and the fallback can still reach a later table.
fn lines_outside_closed_docstrings(lines: &[LineText<'_>]) -> Vec<bool> {
    let mut visible = Vec::with_capacity(lines.len());
    let mut index = 0;
    while let Some(line) = lines.get(index).copied() {
        let Some(fence) = line.docstring_fence() else {
            visible.push(true);
            index += 1;
            continue;
        };
        if let Some(close) = find_docstring_close(lines, index, fence) {
            let hidden = close.saturating_sub(index).saturating_add(1);
            visible.extend(std::iter::repeat_n(false, hidden));
            index = close.saturating_add(1);
        } else {
            visible.push(true);
            index += 1;
        }
    }
    visible
}

/// Find the closing line of a `DocString` that opens at `open_index`.
///
/// `open_index` is a line whose first non-indented token is the fence. When
/// that opening line also carries the closing fence after the token (with
/// only spaces or tabs after it), the `DocString` opens and closes on the same
/// line. Otherwise the first later line whose first non-indented token is the
/// closing fence and which ends at the token closes it. Lines beginning with a
/// `#` comment never close a `DocString`, matching the parser, whose `nl()`
/// rule consumes a trailing comment into the `DocString` body.
fn find_docstring_close(
    lines: &[LineText<'_>],
    open_index: usize,
    fence: DocStringFence,
) -> Option<usize> {
    let token = fence.token();
    let opening_line = lines.get(open_index)?;
    let after_open = opening_line.as_str().strip_prefix(token)?;
    if fence.closes(after_open) {
        return Some(open_index);
    }
    lines
        .iter()
        .enumerate()
        .skip(open_index.saturating_add(1))
        .find_map(|(offset, line)| {
            (!line.as_str().starts_with('#') && fence.closes(line.as_str())).then_some(offset)
        })
}
