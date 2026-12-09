//! Extraction of example tables from scenarios.
//!
//! Every Examples data row is kept as one [`ExampleRowRecord`] carrying its
//! cell values, its inherited tags, and the scenario title rendered against
//! that row. Keeping the three together lets tag filtering retain or discard a
//! whole row without the risk of leaving parallel vectors misaligned.

use proc_macro2::{Span, TokenStream};

use crate::{
    parsing::{placeholder::substitute_placeholders, tags::merge_tag_sets},
    utils::errors::error_to_tokens,
    validation::examples::{
        extract_and_validate_headers,
        flatten_and_validate_rows,
        validate_header_consistency,
    },
};

/// One Examples data row bundled with the metadata derived from its source.
///
/// The record is the row's source identity: filtering moves it as a unit, so
/// its values, inherited tags, and rendered title cannot be separated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ExampleRowRecord {
    /// Cell values in the order of the table's header row.
    pub(crate) values: Vec<String>,
    /// Union of feature, scenario, and Examples-block tags.
    pub(crate) tags: Vec<String>,
    /// Scenario title with this row's placeholders substituted.
    pub(crate) display_name: String,
}

impl ExampleRowRecord {
    /// Returns true when at least one cell contains a value.
    ///
    /// Gherkin has no meaning for a blank row in the middle of a table; the
    /// macros treat it as a readability separator and generate no case for it.
    pub(crate) fn has_values(&self) -> bool { self.values.iter().any(|cell| !cell.is_empty()) }
}

/// Rows parsed from a `Scenario Outline` examples table.
///
/// Each record carries its own values, inherited tags, and rendered display
/// name, so filtering the `rows` collection cannot desynchronize them.
#[derive(Clone, Debug)]
pub(crate) struct ExampleTable {
    /// Column headers shared by every Examples block.
    pub(crate) headers: Vec<String>,
    /// One record per data row, in source order across Examples blocks.
    pub(crate) rows: Vec<ExampleRowRecord>,
}

/// Provides the internal `should_process_outline` operation.
fn should_process_outline(scenario: &gherkin::Scenario) -> bool {
    scenario.keyword == "Scenario Outline" || !scenario.examples.is_empty()
}

/// Provides the internal `get_first_examples_table` operation.
fn get_first_examples_table(scenario: &gherkin::Scenario) -> Result<&gherkin::Table, TokenStream> {
    scenario
        .examples
        .first()
        .and_then(|ex| ex.table.as_ref())
        .ok_or_else(|| {
            error_to_tokens(&syn::Error::new(
                proc_macro2::Span::call_site(),
                format!(
                    "Scenario Outline missing Examples table for '{}'",
                    scenario.name
                ),
            ))
        })
}

/// Render `scenario_name` against the row's own Examples block, so the
/// result never depends on the earlier cross-block header validation.
fn render_display_name(
    scenario_name: &str,
    headers: &[String],
    row: &[String],
) -> Result<String, TokenStream> {
    substitute_placeholders(scenario_name, headers, row).map_err(|error| {
        let message = format!(
            "Placeholder '<{}>' in scenario name not found in Examples table. Available columns: [{}]",
            error.placeholder,
            error.available_columns.join(", "),
        );
        error_to_tokens(&syn::Error::new(Span::call_site(), message))
    })
}

/// Build one whole-row record per data row, in source order.
///
/// Each Examples block contributes its tags merged with `base_tags` to every
/// row after its header. Blocks without a table contribute nothing; the
/// preceding validation routines already reject them for outline scenarios.
fn collect_example_rows(
    scenario: &gherkin::Scenario,
    base_tags: &[String],
) -> Result<Vec<ExampleRowRecord>, TokenStream> {
    let mut records = Vec::new();
    for examples in &scenario.examples {
        let Some(table) = examples.table.as_ref() else {
            continue;
        };
        let Some((headers, data_rows)) = table.rows.split_first() else {
            continue;
        };
        let tags = merge_tag_sets(base_tags, &examples.tags);
        for row in data_rows {
            let display_name = render_display_name(&scenario.name, headers, row)?;
            records.push(ExampleRowRecord {
                values: row.clone(),
                tags: tags.clone(),
                display_name,
            });
        }
    }
    Ok(records)
}

/// Extract examples table data from a scenario if present.
pub(crate) fn extract_examples(
    scenario: &gherkin::Scenario,
    base_tags: &[String],
) -> Result<Option<ExampleTable>, TokenStream> {
    if !should_process_outline(scenario) {
        return Ok(None);
    }

    let first_table = get_first_examples_table(scenario)?;
    let headers = extract_and_validate_headers(first_table)?;
    validate_header_consistency(scenario, &headers)?;
    // Preserve the established malformed-row diagnostic before rendering any
    // title, because rendering assumes each row matches its block's headers.
    flatten_and_validate_rows(scenario, headers.len())?;
    let rows = collect_example_rows(scenario, base_tags)?;

    Ok(Some(ExampleTable { headers, rows }))
}

#[cfg(test)]
mod tests {
    //! Tests for example table extraction and display-name rendering.

    use gherkin::{Examples, LineCol, Scenario, Span, Table};

    use super::{ExampleTable, extract_examples, get_first_examples_table};

    fn empty_scenario() -> Scenario {
        Scenario {
            keyword: String::new(),
            name: String::new(),
            description: None,
            steps: Vec::new(),
            examples: Vec::new(),
            tags: Vec::new(),
            span: Span { start: 0, end: 0 },
            position: LineCol { line: 0, col: 0 },
        }
    }

    fn scenario_outline_without_examples(name: &str) -> Scenario {
        Scenario {
            keyword: "Scenario Outline".into(),
            name: name.to_owned(),
            ..empty_scenario()
        }
    }

    fn table(rows: &[&[&str]]) -> Table {
        Table {
            rows: rows
                .iter()
                .map(|row| row.iter().map(|cell| (*cell).to_owned()).collect())
                .collect(),
            span: Span { start: 0, end: 0 },
            position: LineCol { line: 0, col: 0 },
        }
    }

    fn examples(tags: &[&str], rows: &[&[&str]]) -> Examples {
        Examples {
            keyword: "Examples".into(),
            name: None,
            description: None,
            table: Some(table(rows)),
            tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
            span: Span { start: 0, end: 0 },
            position: LineCol { line: 0, col: 0 },
        }
    }

    fn outline(name: &str, examples: Vec<Examples>) -> Scenario {
        Scenario {
            keyword: "Scenario Outline".into(),
            name: name.to_owned(),
            examples,
            ..empty_scenario()
        }
    }

    fn extract(scenario: &Scenario) -> ExampleTable {
        match extract_examples(scenario, &[]) {
            Ok(Some(table)) => table,
            Ok(None) => panic!("expected an Examples table"),
            Err(error) => panic!("examples extraction failed: {error}"),
        }
    }

    fn display_names(table: &ExampleTable) -> Vec<&str> {
        table
            .rows
            .iter()
            .map(|row| row.display_name.as_str())
            .collect()
    }

    /// Render the standard title for an outline with one Examples block.
    ///
    /// `rows` holds the header row followed by the data rows. Tests that only
    /// vary the rows can share this construction instead of repeating it.
    fn names_for_rows(rows: &[&[&str]]) -> Vec<String> {
        let scenario = outline("Accept the <plan> plan", vec![examples(&[], rows)]);
        let table = extract(&scenario);
        table.rows.into_iter().map(|row| row.display_name).collect()
    }

    #[test]
    fn missing_examples_error_includes_scenario_name() {
        let scenario = scenario_outline_without_examples("outline without examples");

        let tokens =
            get_first_examples_table(&scenario).expect_err("expected missing examples error");

        let message = tokens.to_string();
        assert!(
            message.contains("Scenario Outline missing Examples table"),
            "error message should mention missing examples; got: {message}",
        );
        assert!(
            message.contains(&scenario.name),
            "error message should include scenario name; got: {message}",
        );
    }

    #[test]
    fn renders_title_for_each_examples_row() {
        assert_eq!(
            names_for_rows(&[&["plan"], &["basic"], &["pro"]]),
            ["Accept the basic plan", "Accept the pro plan"],
            "each row must substitute its own value into the title"
        );
    }

    #[test]
    fn renders_repeated_placeholders_and_unicode() {
        let scenario = outline(
            "Réserver <salle> pour <salle>, « <plan> » !",
            vec![examples(&[], &[&["salle", "plan"], &["Étoile", "pro"]])],
        );

        let table = extract(&scenario);

        assert_eq!(
            display_names(&table),
            ["Réserver Étoile pour Étoile, « pro » !"],
            "repeated placeholders and Unicode values must render verbatim"
        );
    }

    #[test]
    fn renders_empty_cell_values_as_empty_text() {
        assert_eq!(
            names_for_rows(&[&["plan"], &[""]]),
            ["Accept the  plan"],
            "an empty cell substitutes an empty string, matching step policy"
        );
    }

    #[test]
    fn renders_each_block_against_its_own_rows_and_tags() {
        let scenario = outline(
            "Accept the <plan> plan",
            vec![
                examples(&["@fast"], &[&["plan"], &["basic"]]),
                examples(&["@slow"], &[&["plan"], &["pro"]]),
            ],
        );

        let table = extract(&scenario);

        assert_eq!(
            display_names(&table),
            ["Accept the basic plan", "Accept the pro plan"],
            "rows from later Examples blocks keep their own rendered titles"
        );
        let Some(first) = table.rows.first() else {
            panic!("the first Examples block should contribute a row");
        };
        let Some(second) = table.rows.get(1) else {
            panic!("the second Examples block should contribute a row");
        };
        assert_eq!(
            first.tags,
            ["@fast"],
            "the first row inherits its block's tags"
        );
        assert_eq!(
            second.tags,
            ["@slow"],
            "the second row inherits its block's tags"
        );
    }

    #[test]
    fn blank_rows_are_retained_with_rendered_names_but_have_no_values() {
        let scenario = outline(
            "Accept the <plan> plan",
            vec![examples(&[], &[&["plan"], &["basic"], &[""], &["pro"]])],
        );

        let table = extract(&scenario);

        assert_eq!(
            display_names(&table),
            [
                "Accept the basic plan",
                "Accept the  plan",
                "Accept the pro plan"
            ],
            "blank separator rows still render, preserving record alignment"
        );
        let Some(blank) = table.rows.get(1) else {
            panic!("the blank separator row should be retained");
        };
        assert!(
            !blank.has_values(),
            "the blank separator row must be recognizable as value-free"
        );
    }

    #[test]
    fn unknown_title_placeholder_reports_available_columns() {
        let scenario = outline(
            "Accept the <missing> plan",
            vec![examples(&[], &[&["plan"], &["pro"]])],
        );

        let Err(tokens) = extract_examples(&scenario, &[]) else {
            panic!("an unknown title placeholder must fail extraction");
        };
        let rendered = tokens.to_string();

        assert!(
            rendered.contains("Placeholder '<missing>' in scenario name"),
            "the diagnostic must identify the scenario-name context: {rendered}"
        );
        assert!(
            rendered.contains("Available columns: [plan]"),
            "the diagnostic must list the available columns: {rendered}"
        );
        assert!(
            rendered.contains("compile_error"),
            "the diagnostic must render as a compile error: {rendered}"
        );
    }
}
