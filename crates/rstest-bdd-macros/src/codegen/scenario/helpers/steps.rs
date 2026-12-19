//! Step token processing and placeholder substitution.
//!
//! A regular scenario converts the parsed steps directly, while a scenario
//! outline substitutes each Examples row's values first. Only `<name>` tokens
//! that exactly name a declared Examples header are references; every other
//! angle-bracket sequence is literal text. Both routes meet in
//! [`step_to_tokens`], so the token shape of a step's value, docstring, and
//! data table exists in one place.

use proc_macro2::TokenStream as TokenStream2;
use quote::{ToTokens, quote};
use rstest_bdd_patterns::find_outline_placeholders;

use super::cell_to_lit;
use crate::codegen::scenario::domain::{Docstring, ExampleHeaders, ExampleRow, StepText};

/// Result type for substituted step content: (text, docstring, table).
type SubstitutedStepContent = (String, Option<String>, Option<Vec<Vec<String>>>);

/// Tokens for one step's value, docstring, and data table, in that order.
type StepContentTokens = (TokenStream2, TokenStream2, TokenStream2);

/// Tokens for one step: its executor content and its diagnostic source pair.
type StepTokens = (StepContentTokens, TokenStream2);

/// Processed tokens for every step of a scenario or outline row.
#[derive(Debug)]
pub(crate) struct ProcessedStepTokens {
    /// Semantic keyword tokens sent to the executor.
    pub(crate) keyword_tokens: Vec<TokenStream2>,
    /// Executed text tokens sent to the executor.
    pub(crate) values: Vec<TokenStream2>,
    /// Optional docstring tokens sent to the executor.
    pub(crate) docstrings: Vec<TokenStream2>,
    /// Optional data-table tokens sent to the executor.
    pub(crate) tables: Vec<TokenStream2>,
    /// One `(authored keyword, executed text)` tuple literal per step.
    pub(crate) step_sources: Vec<TokenStream2>,
}

/// Context for placeholder substitution containing headers and row values.
pub(crate) struct SubstitutionContext<'a> {
    /// Column headers from the Examples table.
    pub(crate) headers: &'a ExampleHeaders,
    /// Row values aligned with headers.
    pub(crate) row: &'a ExampleRow,
}

impl<'a> SubstitutionContext<'a> {
    /// Creates a new substitution context.
    pub(crate) fn new(headers: &'a ExampleHeaders, row: &'a ExampleRow) -> Self {
        Self { headers, row }
    }
}

/// Provides the internal `resolve_keyword_tokens` operation.
fn resolve_keyword_tokens(steps: &[crate::parsing::feature::ParsedStep]) -> Vec<TokenStream2> {
    // Resolve textual conjunctions (And/But) to the previous primary keyword
    // without depending on the validation module, which is behind an optional
    // feature. We seed with the first primary keyword or Given by default.
    let mut prev = steps
        .iter()
        .find_map(|s| match s.keyword {
            crate::StepKeyword::And | crate::StepKeyword::But => None,
            other => Some(other),
        })
        .or(Some(crate::StepKeyword::Given));
    steps
        .iter()
        .map(move |s| s.keyword.resolve(&mut prev))
        .map(|kw| kw.to_token_stream())
        .collect()
}

/// Render a step's data table as a `&[&[&str]]` literal.
///
/// The literal must be valid inside the `const` that holds every outline
/// row's steps, so rows are unsized with `as` coercions rather than range
/// indexing, which calls the non-const `Index` impl. For example, the rows
/// `[["a", "b"]]` render as `Some(&[&["a", "b"] as &[&str]] as &[&[&str]])`.
pub(crate) fn generate_table_tokens(table: Option<&[Vec<String>]>) -> TokenStream2 {
    table.map_or_else(
        || quote! { None },
        |rows| {
            if rows.is_empty() {
                // Explicitly type the empty slice to avoid inference pitfalls when no rows exist.
                quote! { Some(&[] as &[&[&str]]) }
            } else {
                let row_tokens = rows.iter().map(|row| {
                    let cells = row.iter().map(|cell| {
                        let lit = cell_to_lit(cell);
                        quote! { #lit }
                    });
                    quote! { &[#(#cells),*] as &[&str] }
                });
                quote! { Some(&[#(#row_tokens),*] as &[&[&str]]) }
            }
        },
    )
}

/// Convert one step's content into value, docstring, and table tokens.
///
/// This is the single place step literals are built, so a regular scenario and
/// a scenario outline cannot disagree about their shape. The value is always a
/// string literal; the docstring is `None` or `Some("…")`; the table is `None`,
/// `Some(&[])`, or `Some(&[&[…] as &[&str]] as &[&[&str]])`.
///
/// # Examples
///
/// ```rust,ignore
/// let step = ParsedStep {
///     keyword: StepKeyword::Given,
///     source: crate::parsing::feature::StepSource::default(),
///     text: "I have 5 apples".into(),
///     docstring: None,
///     table: None,
///     span: proc_macro2::Span::call_site(),
/// };
/// let (value, docstring, table) = step_content_to_tokens(&step.text, None, None);
/// assert_eq!(value.to_string(), "\"I have 5 apples\"");
/// assert_eq!(docstring.to_string(), "None");
/// assert_eq!(table.to_string(), "None");
/// ```
fn step_content_to_tokens(
    text: &str,
    docstring: Option<&str>,
    table: Option<&[Vec<String>]>,
) -> StepContentTokens {
    let value_lit = cell_to_lit(text);
    let docstring_tokens = docstring.map_or_else(
        || quote! { None },
        |content| {
            let lit = syn::LitStr::new(content, proc_macro2::Span::call_site());
            quote! { Some(#lit) }
        },
    );
    (
        quote! { #value_lit },
        docstring_tokens,
        generate_table_tokens(table),
    )
}

/// Return the authored keyword for diagnostics, falling back to the semantic
/// keyword for synthetic fixtures built without parser source data.
fn authored_keyword(step: &crate::parsing::feature::ParsedStep) -> String {
    if step.source.keyword.is_empty() {
        step.keyword.as_str().to_owned()
    } else {
        step.source.keyword.clone()
    }
}

/// Build the `(authored keyword, executed text)` literal pair for failure
/// diagnostics.
fn step_source_tokens(step: &crate::parsing::feature::ParsedStep, text: &str) -> TokenStream2 {
    let keyword = authored_keyword(step);
    let keyword_lit = cell_to_lit(&keyword);
    let text_lit = cell_to_lit(text);
    quote! { (#keyword_lit, #text_lit) }
}

/// Convert one parsed step into executor and diagnostic source tokens,
/// optionally substituting placeholders.
///
/// `context` is `None` for a regular scenario, where the step is used as
/// parsed, and `Some` for a scenario outline, where the Examples row's values
/// replace `<placeholder>` tokens in the step text, docstring, and table cells.
/// The substituted text used for the executor is also captured in the returned
/// source pair, so diagnostics cannot disagree with what ran.
fn step_to_tokens(
    step: &crate::parsing::feature::ParsedStep,
    context: Option<&SubstitutionContext<'_>>,
) -> StepTokens {
    let Some(context) = context else {
        let body_tokens =
            step_content_to_tokens(&step.text, step.docstring.as_deref(), step.table.as_deref());
        return (body_tokens, step_source_tokens(step, &step.text));
    };

    let step_text = StepText::new(step.text.clone());
    let step_docstring = step
        .docstring
        .as_ref()
        .map(|doc| Docstring::new(doc.clone()));
    let (text, docstring, table) = substitute_step_content(
        &step_text,
        step_docstring.as_ref(),
        step.table.as_deref(),
        context,
    );

    let body_tokens = step_content_to_tokens(&text, docstring.as_deref(), table.as_deref());
    (body_tokens, step_source_tokens(step, &text))
}

/// Process every step into parallel executor token vectors and diagnostic
/// source pairs.
///
/// Resolving keywords is a cross-step pass: `And` and `But` inherit the
/// previous primary keyword, so it cannot be folded into the per-step loop.
fn process_steps_with_context(
    steps: &[crate::parsing::feature::ParsedStep],
    context: Option<&SubstitutionContext<'_>>,
) -> ProcessedStepTokens {
    let keyword_tokens = resolve_keyword_tokens(steps);
    debug_assert_eq!(keyword_tokens.len(), steps.len());

    let mut values = Vec::with_capacity(steps.len());
    let mut docstrings = Vec::with_capacity(steps.len());
    let mut tables = Vec::with_capacity(steps.len());
    let mut step_sources = Vec::with_capacity(steps.len());
    for step in steps {
        let ((value, docstring, table), source) = step_to_tokens(step, context);
        values.push(value);
        docstrings.push(docstring);
        tables.push(table);
        step_sources.push(source);
    }

    ProcessedStepTokens {
        keyword_tokens,
        values,
        docstrings,
        tables,
        step_sources,
    }
}

/// Process parsed steps into tokens for keywords, values, tables, and
/// diagnostic source pairs.
///
/// # Examples
/// ```rust,ignore
/// use crate::StepKeyword;
/// use crate::parsing::feature::ParsedStep;
/// // Note: `span` is available only with the `compile-time-validation` feature.
/// let steps = vec![ParsedStep {
///     keyword: StepKeyword::Given,
///     source: crate::parsing::feature::StepSource::default(),
///     text: "x".into(),
///     docstring: None,
///     table: None,
///     span: proc_macro2::Span::call_site(),
/// }];
/// let processed = process_steps(&steps);
/// assert_eq!(processed.values.len(), 1, "one step yields one value");
/// ```
pub(crate) fn process_steps(steps: &[crate::parsing::feature::ParsedStep]) -> ProcessedStepTokens {
    process_steps_with_context(steps, None)
}

/// Convert each step's optional source line into an `Option<u32>` token.
///
/// The generated step loop keeps this array beside the step tuples, so a
/// failure or skip can name the step's own line. A missing line stays `None`
/// rather than inventing a position.
pub(crate) fn process_step_lines(lines: &[Option<u32>]) -> Vec<TokenStream2> {
    lines
        .iter()
        .map(|line| {
            line.map_or_else(
                || quote! { None },
                |line| {
                    let literal =
                        syn::LitInt::new(&line.to_string(), proc_macro2::Span::call_site());
                    quote! { Some(#literal) }
                },
            )
        })
        .collect()
}

/// Substitutes declared Examples references in one text value.
///
/// Matches come from the original text only, and each row value is copied
/// once, so a value that itself looks like a reference stays verbatim.
fn substitute_text(text: &str, context: &SubstitutionContext<'_>) -> String {
    let references = find_outline_placeholders(text, context.headers.as_slice());
    if references.is_empty() {
        return text.to_owned();
    }

    let mut rendered = String::with_capacity(text.len());
    let mut cursor = 0;
    for reference in references {
        push_source_range(&mut rendered, text, cursor, reference.range.start);
        let Some(value) = context.row.as_slice().get(reference.header_index) else {
            panic!("row length must match headers length; this indicates a parsing bug");
        };
        rendered.push_str(value);
        cursor = reference.range.end;
    }
    push_source_range(&mut rendered, text, cursor, text.len());
    rendered
}

/// Copies `text[start..end]` into `output`.
///
/// The offsets come from the reference matcher over the same text, so they
/// always fall on character boundaries.
fn push_source_range(output: &mut String, text: &str, start: usize, end: usize) {
    let Some(fragment) = text.get(start..end) else {
        unreachable!("outline reference ranges are valid character boundaries");
    };
    output.push_str(fragment);
}

/// Provides the internal `substitute_table_placeholders` operation.
fn substitute_table_placeholders(
    table: &[Vec<String>],
    context: &SubstitutionContext<'_>,
) -> Vec<Vec<String>> {
    table
        .iter()
        .map(|table_row| {
            table_row
                .iter()
                .map(|cell| substitute_text(cell, context))
                .collect()
        })
        .collect()
}

/// Substitutes declared references in step text, docstring, and table cells.
///
/// Returns the substituted text, docstring, and table for a single step given
/// the substitution context containing Examples table headers and row values.
fn substitute_step_content(
    text: &StepText,
    docstring: Option<&Docstring>,
    table: Option<&[Vec<String>]>,
    context: &SubstitutionContext<'_>,
) -> SubstitutedStepContent {
    let substituted_text = substitute_text(text.as_str(), context);
    let substituted_docstring = docstring.map(|d| substitute_text(d.as_str(), context));
    let substituted_table = table.map(|t| substitute_table_placeholders(t, context));

    (substituted_text, substituted_docstring, substituted_table)
}

/// Process steps with placeholder substitution for one Examples row.
///
/// Substitutes declared Examples references in step text, docstrings, and
/// table cells with values from the given Examples row, then converts to token
/// streams.
///
/// # Arguments
///
/// * `steps` - The parsed steps from the scenario
/// * `headers` - Column headers from the Examples table
/// * `row` - Values for the current row, aligned with headers
///
/// # Returns
///
/// The processed executor tokens and diagnostic source pairs with all declared
/// references substituted.
pub(crate) fn process_steps_substituted(
    steps: &[crate::parsing::feature::ParsedStep],
    headers: &ExampleHeaders,
    row: &ExampleRow,
) -> ProcessedStepTokens {
    let context = SubstitutionContext::new(headers, row);
    process_steps_with_context(steps, Some(&context))
}
