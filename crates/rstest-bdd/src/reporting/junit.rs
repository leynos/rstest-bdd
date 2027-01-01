//! JUnit XML writer for scenario outcome records.
//!
//! The writer produces a single `<testsuite>` document that callers can feed to
//! CI systems expecting JUnit reports. Each skipped scenario includes a
//! `<skipped>` child with an optional `message` attribute to preserve the
//! originating reason.

use std::fmt::{self, Write};

use super::{FailedScenario, ScenarioRecord, ScenarioStatus, SkippedScenario, snapshot};

/// Failure text emitted when skip policy turns a skip into a failure.
const FAIL_ON_SKIPPED_MESSAGE: &str = "Scenario skipped with fail_on_skipped enabled";

/// The three `JUnit` suite totals one record contributes to.
///
/// One pure mapping is used by the suite header and by tests, so the count
/// table cannot drift between the writer and its specification. A passed
/// record contributes `(1, 0, 0)`, an ordinary skip `(1, 1, 0)`, a forced skip
/// `(1, 1, 1)` — including a precondition skip that skip policy forces to
/// fail — and a failure `(1, 0, 1)`.
///
/// # Examples
/// ```
/// use rstest_bdd::reporting::{ScenarioMetadata, ScenarioRecord, ScenarioStatus, junit};
///
/// let record = ScenarioRecord::from_metadata(
///     ScenarioMetadata::new("feature", "scenario", 1, Vec::new()),
///     ScenarioStatus::Passed,
/// );
/// assert_eq!(junit::counts(&record), (1, 0, 0));
/// ```
#[must_use]
pub fn counts(record: &ScenarioRecord) -> (usize, usize, usize) {
    match record.status() {
        ScenarioStatus::Passed => (1, 0, 0),
        ScenarioStatus::Skipped(details) => {
            if details.forced_failure() {
                (1, 1, 1)
            } else {
                (1, 1, 0)
            }
        }
        ScenarioStatus::Failed(_) => (1, 0, 1),
    }
}

/// Render the supplied scenario records as a `JUnit` XML document.
///
/// # Examples
/// ```
/// use rstest_bdd::reporting::{ScenarioMetadata, ScenarioRecord, ScenarioStatus, junit};
///
/// let metadata = ScenarioMetadata::new("feature", "scenario", 1, Vec::new());
/// let records = vec![ScenarioRecord::from_metadata(
///     metadata,
///     ScenarioStatus::Passed,
/// )];
/// let mut output = String::new();
/// junit::write(&mut output, &records).unwrap();
/// assert!(output.contains("<testsuite"));
/// ```
///
/// # Errors
/// Returns an error if writing to the provided formatter fails.
pub fn write<W: Write>(writer: &mut W, records: &[ScenarioRecord]) -> fmt::Result {
    let (mut tests, mut skipped, mut failures) = (0, 0, 0);
    for record in records {
        let (record_tests, record_skipped, record_failures) = counts(record);
        tests += record_tests;
        skipped += record_skipped;
        failures += record_failures;
    }
    writer.write_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n")?;
    writeln!(
        writer,
        "<testsuite name=\"rstest-bdd\" tests=\"{tests}\" failures=\"{failures}\" skipped=\"{skipped}\">",
    )?;
    for record in records {
        write_testcase(writer, record)?;
    }
    writer.write_str("</testsuite>\n")
}

/// Write one `<testcase>` element for `record`.
fn write_testcase<W: Write>(writer: &mut W, record: &ScenarioRecord) -> fmt::Result {
    writer.write_str("  <testcase name=\"")?;
    write_escaped(writer, record.scenario_name())?;
    writer.write_str("\" classname=\"")?;
    write_escaped(writer, record.feature_path())?;
    writer.write_char('"')?;
    match record.status() {
        ScenarioStatus::Passed => writer.write_str(" />\n"),
        ScenarioStatus::Skipped(details) => write_skipped_testcase(writer, details),
        ScenarioStatus::Failed(details) => write_failed_testcase(writer, details),
    }
}

/// Write the body of a `<testcase>` whose scenario failed.
///
/// The `<failure>` element carries the failure kind as its `type` and the
/// terminal location, when known, as its text. Both are XML-escaped through
/// the same helper the skip path uses.
fn write_failed_testcase<W: Write>(writer: &mut W, details: &FailedScenario) -> fmt::Result {
    writer.write_str(">\n")?;
    writer.write_str("    <failure type=\"")?;
    writer.write_str(crate::reporting::failure_kind_label(details.kind()))?;
    writer.write_str("\">")?;
    if let Some(location) = format_terminal(details) {
        write_escaped(writer, &location)?;
    }
    writer.write_str("</failure>\n")?;
    writer.write_str("  </testcase>\n")
}

/// Render `path:line:column` for the terminal location, when any is known.
fn format_terminal(details: &FailedScenario) -> Option<String> {
    let path = details.terminal_path()?;
    let line = details.terminal_line()?;
    Some(details.terminal_column().map_or_else(
        || format!("{path}:{line}"),
        |column| format!("{path}:{line}:{column}"),
    ))
}

/// Write the body of a `<testcase>` whose scenario was skipped.
///
/// The two optional parts are each written by their own function so this one
/// stays a straight sequence of writes: the message attribute and the
/// fail-on-skipped `<failure>` element are independent decisions, and keeping
/// both branches here would give the function two separate clusters of
/// conditional logic.
fn write_skipped_testcase<W: Write>(writer: &mut W, details: &SkippedScenario) -> fmt::Result {
    writer.write_str(">\n")?;
    writer.write_str("    <skipped")?;
    write_skip_message(writer, details.message())?;
    writer.write_str(" />\n")?;
    write_forced_failure(writer, details.forced_failure())?;
    writer.write_str("  </testcase>\n")
}

/// Write the `message` attribute of a `<skipped>` element, when there is one.
fn write_skip_message<W: Write>(writer: &mut W, message: Option<&str>) -> fmt::Result {
    let Some(message) = message else {
        return Ok(());
    };
    writer.write_str(" message=\"")?;
    write_escaped(writer, message)?;
    writer.write_char('"')
}

/// Write the `<failure>` element for a skip the policy turned into a failure.
fn write_forced_failure<W: Write>(writer: &mut W, forced: bool) -> fmt::Result {
    if !forced {
        return Ok(());
    }
    writer.write_str("    <failure type=\"fail_on_skipped\">")?;
    writer.write_str(FAIL_ON_SKIPPED_MESSAGE)?;
    writer.write_str("</failure>\n")
}

/// Render the collector snapshot as a `JUnit` XML document.
///
/// # Examples
/// ```
/// use rstest_bdd::reporting::{ScenarioMetadata, ScenarioRecord, ScenarioStatus, junit, record};
///
/// let metadata = ScenarioMetadata::new("feature", "scenario", 1, Vec::new());
/// record(ScenarioRecord::from_metadata(
///     metadata,
///     ScenarioStatus::Passed,
/// ));
/// let mut output = String::new();
/// junit::write_snapshot(&mut output).unwrap();
/// assert!(output.contains("</testsuite>"));
/// ```
///
/// # Errors
/// Returns an error if writing to the provided formatter fails.
pub fn write_snapshot<W: Write>(writer: &mut W) -> fmt::Result {
    let snapshot = snapshot();
    write(writer, &snapshot)
}

/// Write a string with XML-sensitive characters escaped.
fn write_escaped<W: Write>(writer: &mut W, value: &str) -> fmt::Result {
    for character in value.chars() {
        write_escaped_character(writer, character)?;
    }
    Ok(())
}

/// Write one character, escaped if XML requires it.
fn write_escaped_character<W: Write>(writer: &mut W, character: char) -> fmt::Result {
    const INVALID_REPLACEMENT: &str = "&#xFFFD;";
    if !is_valid_xml_character(character) {
        return writer.write_str(INVALID_REPLACEMENT);
    }
    let escaped = match character {
        '&' => "&amp;",
        '<' => "&lt;",
        '>' => "&gt;",
        '"' => "&quot;",
        '\'' => "&apos;",
        other => return writer.write_char(other),
    };
    writer.write_str(escaped)
}

/// Report whether a character is permitted in XML 1.0 text.
fn is_valid_xml_character(character: char) -> bool {
    matches!(
        u32::from(character),
        0x09 | 0x0A | 0x0D
            | 0x20..=0xD7FF
            | 0xE000..=0xFFFD
            | 0x1_0000..=0x10_FFFF
    )
}
