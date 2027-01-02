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

use super::cell_to_lit;
use crate::parsing::outline_substitution::{RowView, SubstitutionPlan, TemplateSpec};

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

/// Convert one parsed step into executor and diagnostic source tokens.
///
/// A regular scenario renders the parsed text unchanged; an outline renders
/// it through the shared substitution plan, so the text captured for the
/// executor is also the text captured in the diagnostic source pair.
fn step_to_tokens(step: &crate::parsing::feature::ParsedStep) -> StepTokens {
    let body_tokens =
        step_content_to_tokens(&step.text, step.docstring.as_deref(), step.table.as_deref());
    (body_tokens, step_source_tokens(step, &step.text))
}

/// Process every step into parallel executor token vectors and diagnostic
/// source pairs.
///
/// Resolving keywords is a cross-step pass: `And` and `But` inherit the
/// previous primary keyword, so it cannot be folded into the per-step loop.
fn process_steps_plain(steps: &[crate::parsing::feature::ParsedStep]) -> ProcessedStepTokens {
    let keyword_tokens = resolve_keyword_tokens(steps);
    debug_assert_eq!(keyword_tokens.len(), steps.len());

    let mut values = Vec::with_capacity(steps.len());
    let mut docstrings = Vec::with_capacity(steps.len());
    let mut tables = Vec::with_capacity(steps.len());
    let mut step_sources = Vec::with_capacity(steps.len());
    for step in steps {
        let ((value, docstring, table), source) = step_to_tokens(step);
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
    process_steps_plain(steps)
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

/// Substitute one row's cells into every step of an outline.
///
/// The title, step text, docstring, and table cells all render through the
/// one [`SubstitutionPlan`], so they share the declared-header matcher, the
/// width check, and the ordered splice. `steps` is rendered in source order;
/// the first failure is returned as one contextual compile-time error.
///
/// # Errors
///
/// Returns the diagnostic tokens for a row whose width disagrees with the
/// block's headers, or for a splice whose emitted length overflows.
pub(crate) fn process_outline_steps(
    steps: &[crate::parsing::feature::ParsedStep],
    plan: &mut SubstitutionPlan<'_>,
    cells: &[String],
    local_row: usize,
) -> Result<ProcessedStepTokens, TokenStream2> {
    let keyword_tokens = resolve_keyword_tokens(steps);
    debug_assert_eq!(keyword_tokens.len(), steps.len());

    let row = RowView::new(cells, local_row);
    let mut rendered = Vec::with_capacity(steps.len());
    for (index, step) in steps.iter().enumerate() {
        let step_number = index + 1;
        let text_field = format!("step {step_number} text");
        let text = render_field(plan, &text_field, &step.text, row)?;
        let docstring = step
            .docstring
            .as_deref()
            .map(|content| {
                let field = format!("step {step_number} DocString");
                render_field(plan, &field, content, row)
            })
            .transpose()?;
        let table = step
            .table
            .as_deref()
            .map(|rows| render_outline_table(plan, step_number, rows, row))
            .transpose()?;
        rendered.push((step, text, docstring, table));
    }

    let mut values = Vec::with_capacity(rendered.len());
    let mut docstrings = Vec::with_capacity(rendered.len());
    let mut tables = Vec::with_capacity(rendered.len());
    let mut step_sources = Vec::with_capacity(rendered.len());
    for (step, text, docstring, table) in rendered {
        let (value, docstring_tokens, table_tokens) =
            step_content_to_tokens(&text, docstring.as_deref(), table.as_deref());
        values.push(value);
        docstrings.push(docstring_tokens);
        tables.push(table_tokens);
        step_sources.push(step_source_tokens(step, &text));
    }

    Ok(ProcessedStepTokens {
        keyword_tokens,
        values,
        docstrings,
        tables,
        step_sources,
    })
}

/// Render one step's data table, cell by cell, for one outline row.
fn render_outline_table(
    plan: &mut SubstitutionPlan<'_>,
    step_number: usize,
    rows: &[Vec<String>],
    row: RowView<'_>,
) -> Result<Vec<Vec<String>>, TokenStream2> {
    rows.iter()
        .enumerate()
        .map(|(row_index, cells)| {
            cells
                .iter()
                .enumerate()
                .map(|(cell_index, cell)| {
                    let field = format!(
                        "step {step_number} table cell (row {}, column {})",
                        row_index + 1,
                        cell_index + 1,
                    );
                    render_field(plan, &field, cell, row)
                })
                .collect()
        })
        .collect()
}

/// Render one text-bearing field through the plan.
fn render_field(
    plan: &mut SubstitutionPlan<'_>,
    place: &str,
    template: &str,
    row: RowView<'_>,
) -> Result<String, TokenStream2> {
    let spec = TemplateSpec::new(template, place);
    let slot = plan.register(&spec);
    plan.render(slot, &spec, row)
        .map(std::borrow::Cow::into_owned)
        .map_err(crate::parsing::outline_substitution::SubstitutionFailure::into_tokens)
}
