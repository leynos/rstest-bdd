//! One checked substitution plan for Scenario Outline content.
//!
//! Titles, step text, `DocStrings`, and data-table cells all use the declared
//! header rule from `rstest_bdd_patterns::find_outline_placeholders`, so this
//! module is the single owner of turning that rule into rendered text. Earlier
//! code kept one substitution loop for titles and another for steps, and the
//! two disagreed about a row that lacked a referenced cell.
//!
//! A [`SubstitutionPlan`] holds one Examples block's headers and the match
//! lists of the templates that reference a declared header. Each rendering
//! phase builds its plan once per Examples block, registering every authored
//! template (the scenario title during lowering, or a set of step fields
//! during codegen) once, then renders every row of that block against the same
//! registration. A template without references gets an inert slot that retains
//! no match list and borrows its source text.
//!
//! Rendering never scans inserted material. Matches come from the original
//! template, the emitted byte length is summed with checked arithmetic before
//! the output buffer is reserved, and the ordered splice copies each original
//! gap exactly once and each reference's cell once. Row width is enforced
//! before rendering, and every refusal becomes one contextual compile-time
//! error.

use std::borrow::Cow;

use proc_macro2::TokenStream;
use rstest_bdd_patterns::{OutlinePlaceholder, find_outline_placeholders};

use crate::{
    parsing::examples::ExampleBlock,
    utils::errors::error_to_tokens,
    validation::examples::{RowLocation, validate_row_width},
};

mod kernel;

/// Describes one text-bearing template rendered from Examples rows.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TemplateSpec<'t> {
    /// Original text; matches are found in this text only.
    pub(crate) template: &'t str,
    /// What names the field in diagnostics, e.g. `scenario title` or
    /// `step 2 text`.
    pub(crate) field: &'t str,
}

impl<'t> TemplateSpec<'t> {
    /// Describe a whole-text template.
    pub(crate) const fn new(template: &'t str, field: &'t str) -> Self { Self { template, field } }
}

/// Identifies a registered template inside one [`SubstitutionPlan`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlanSlot(usize);

/// The row cells and row number handed to one render call.
///
/// Bundling the row's data keeps the renderer's signature about the template
/// being rendered; the width check, the splice, and the diagnostics all read
/// the same row pair.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RowView<'a> {
    /// Cell values supplied by the row, one per declared column.
    cells: &'a [String],
    /// One-based, header-inclusive row position used in diagnostics.
    local_row: usize,
}

impl<'a> RowView<'a> {
    /// Pair one row's cells with its one-based, header-inclusive row number.
    pub(crate) const fn new(cells: &'a [String], local_row: usize) -> Self {
        Self { cells, local_row }
    }
}

/// One registered template and what the plan retains for it.
///
/// The identity strings live once per template, not once per row, so a
/// repeated registration compares borrowed slices and allocates nothing.
#[derive(Debug)]
struct Slot {
    /// The template the references were matched against.
    template: String,
    /// What names the field in diagnostics.
    field: String,
    /// What the plan retains for this template.
    plan: SlotPlan,
}

/// What a slot retains for its template.
#[derive(Debug)]
enum SlotPlan {
    /// No declared references: every row renders the original text.
    Inert,
    /// References in source order, each with its owning header index.
    Active {
        /// References in source order.
        references: Vec<OutlinePlaceholder>,
    },
}

/// One Examples block's substitution plan.
///
/// The plan borrows the block's headers and owns one key per distinct
/// registered template. Duplicate templates (the same text under the same
/// field name) share one slot.
#[derive(Debug)]
pub(crate) struct SubstitutionPlan<'h> {
    /// Headers of the owning Examples block.
    headers: &'h [String],
    /// Zero-based ordinal of the owning Examples block.
    block_ordinal: usize,
    /// One-based line of the owning `Examples:` keyword.
    block_line: usize,
    /// Per-template match plans; empty for inert templates.
    slots: Vec<Slot>,
    /// How many times the matcher ran for this plan, for measurement tests.
    #[cfg(test)]
    match_list_builds: usize,
}

impl<'h> SubstitutionPlan<'h> {
    /// Build a plan over one block's headers and block location.
    pub(crate) fn for_block(block: &'h ExampleBlock) -> Self {
        Self::for_headers(&block.headers, block.ordinal, block.line)
    }

    /// Build a plan over explicit headers and block location.
    pub(crate) fn for_headers(
        headers: &'h [String],
        block_ordinal: usize,
        block_line: usize,
    ) -> Self {
        Self {
            headers,
            block_ordinal,
            block_line,
            slots: Vec::new(),
            #[cfg(test)]
            match_list_builds: 0,
        }
    }

    /// Return the number of references retained across all active slots.
    #[cfg(test)]
    pub(crate) fn retained_reference_count(&self) -> usize {
        self.slots
            .iter()
            .map(|slot| match &slot.plan {
                SlotPlan::Active { references } => references.len(),
                SlotPlan::Inert => 0,
            })
            .sum()
    }

    /// Return how many times this plan ran the declared-header matcher.
    #[cfg(test)]
    pub(crate) fn match_list_builds(&self) -> usize { self.match_list_builds }

    /// Return the number of template slots this plan holds.
    #[cfg(test)]
    pub(crate) fn slot_count(&self) -> usize { self.slots.len() }

    /// Register `references` directly, bypassing the matcher.
    ///
    /// Only unit tests call this, to hand the kernel a reference list the
    /// declared-header matcher would never produce.
    #[cfg(test)]
    pub(crate) fn push_active_for_test(
        &mut self,
        template: &str,
        references: Vec<OutlinePlaceholder>,
    ) -> PlanSlot {
        let slot = PlanSlot(self.slots.len());
        self.slots.push(Slot {
            template: template.to_owned(),
            field: String::from("test field"),
            plan: SlotPlan::Active { references },
        });
        slot
    }

    /// Register `spec` once and return the slot shared by all its rows.
    ///
    /// Registration runs once per row per field. A borrowed linear scan over
    /// the plan's slots compares slices and allocates nothing; a nested hash
    /// index measured more allocation calls (one per distinct slot) and no
    /// consistent time advantage on a 111-field outline, so the simpler scan
    /// is kept. A new slot allocates its template and field names once.
    pub(crate) fn register(&mut self, spec: &TemplateSpec<'_>) -> PlanSlot {
        if let Some(index) = self
            .slots
            .iter()
            .position(|slot| slot.template == spec.template && slot.field == spec.field)
        {
            return PlanSlot(index);
        }
        let references = find_outline_placeholders(spec.template, self.headers);
        #[cfg(test)]
        {
            self.match_list_builds += 1;
        }
        let plan = if references.is_empty() {
            SlotPlan::Inert
        } else {
            SlotPlan::Active { references }
        };
        let slot = PlanSlot(self.slots.len());
        self.slots.push(Slot {
            template: spec.template.to_owned(),
            field: spec.field.to_owned(),
            plan,
        });
        slot
    }

    /// Render one registered template for a row.
    ///
    /// `row` carries the one-based, header-inclusive row position used in
    /// the width diagnostic. Width is checked before rendering whenever the
    /// template references a declared header; the exact emitted byte length
    /// is then checked before the output buffer is reserved. A slot registered
    /// for another template is refused, so callers keep `register` and `render`
    /// paired on the same [`TemplateSpec`]. An inert template borrows its
    /// original text; an active template returns the spliced output.
    pub(crate) fn render<'s>(
        &self,
        slot: PlanSlot,
        spec: &TemplateSpec<'s>,
        row: RowView<'_>,
    ) -> Result<Cow<'s, str>, SubstitutionFailure> {
        let Some(registered) = self.slots.get(slot.0) else {
            return Err(SubstitutionFailure {
                message: format!("outline plan slot {} is not registered", slot.0),
            });
        };
        if registered.template != spec.template {
            return Err(SubstitutionFailure {
                message: format!(
                    "outline plan slot {} was registered for a different template",
                    slot.0
                ),
            });
        }
        let SlotPlan::Active { references } = &registered.plan else {
            return Ok(Cow::Borrowed(spec.template));
        };
        let location = RowLocation::new(row.local_row, self.block_ordinal, self.block_line);
        if validate_row_width(row.cells, self.headers.len(), location).is_err() {
            return Err(SubstitutionFailure {
                message: self.width_message(*spec, row, references),
            });
        }
        kernel::render_active(spec.template, references, row.cells, self.headers.len())
            .map(Cow::Owned)
            .map_err(|error| SubstitutionFailure {
                message: format!(
                    "{}: {}",
                    kernel::describe(&error),
                    self.context(*spec, row.local_row)
                ),
            })
    }

    /// Describe a refused row, naming the field and any missing referenced
    /// column.
    ///
    /// The early width validator has already reported malformed source rows
    /// before rendering; this message is the renderer's defensive failure when
    /// a row reaches it without a cell for a referenced header.
    fn width_message(
        &self,
        spec: TemplateSpec<'_>,
        row: RowView<'_>,
        references: &[OutlinePlaceholder],
    ) -> String {
        let context = self.context(spec, row.local_row);
        let missing_column = references
            .iter()
            .find(|reference| reference.header_index >= row.cells.len())
            .and_then(|reference| self.headers.get(reference.header_index));
        missing_column.map_or_else(
            || {
                format!(
                    "{context}: row has {} columns, expected {}",
                    row.cells.len(),
                    self.headers.len(),
                )
            },
            |column| {
                format!(
                    concat!(
                        "{}: missing value for referenced column `{}`; ",
                        "row has {} columns, expected {}",
                    ),
                    context,
                    column,
                    row.cells.len(),
                    self.headers.len(),
                )
            },
        )
    }

    /// Describe the field, block, and row of one render attempt.
    fn context(&self, spec: TemplateSpec<'_>, local_row: usize) -> String {
        format!(
            "{} in Examples block {} (line {}), row {local_row}",
            spec.field,
            self.block_ordinal + 1,
            self.block_line,
        )
    }
}

/// Why a template could not render for one row.
#[derive(Debug)]
pub(crate) struct SubstitutionFailure {
    /// Message ready for one compile-time error.
    message: String,
}

impl SubstitutionFailure {
    /// Return the diagnostic tokens the expansion should emit.
    pub(crate) fn into_tokens(self) -> TokenStream { diagnostic(&self.message) }

    /// Return the human-readable message, for tests.
    #[cfg(test)]
    pub(crate) fn message(&self) -> &str { &self.message }
}

/// Build one compile-time diagnostic.
fn diagnostic(message: &str) -> TokenStream {
    error_to_tokens(&syn::Error::new(proc_macro2::Span::call_site(), message))
}

#[cfg(test)]
#[path = "outline_substitution_properties.rs"]
mod properties;
#[cfg(test)]
#[path = "outline_substitution_tests.rs"]
mod tests;
