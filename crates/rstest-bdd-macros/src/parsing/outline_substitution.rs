//! One checked substitution plan for Scenario Outline content.
//!
//! Titles, step text, `DocStrings`, and data-table cells all use the declared
//! header rule from `rstest_bdd_patterns::find_outline_placeholders`, so this
//! module is the single owner of turning that rule into rendered text. Earlier
//! code kept one substitution loop for titles and another for steps, and the
//! two disagreed about a row that lacked a referenced cell.
//!
//! A [`SubstitutionPlan`] holds one Examples block's headers and the match
//! lists of the templates that reference a declared header. The outline
//! assembler builds the plan once per block, registering every authored
//! template (a scenario title, or a set of step fields) once, then renders
//! every row of that block against the same registration. A template without
//! references gets an inert slot that retains no match list and renders by
//! cloning its source.
//!
//! Rendering never scans inserted material. Matches come from the original
//! template, the emitted byte length is summed with checked arithmetic before
//! the output buffer is reserved, and the ordered splice copies each original
//! gap exactly once and each reference's cell once. Row width is enforced
//! before rendering, and every refusal becomes one contextual compile-time
//! error.

use std::collections::HashMap;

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

/// What a slot retains for its template.
#[derive(Debug)]
enum SlotPlan {
    /// No declared references: every row renders the original text.
    Inert,
    /// The references in source order with their owning header index.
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
    slots: Vec<SlotPlan>,
    /// Template identity to slot, shared by duplicate registrations.
    lookup: HashMap<(String, String), PlanSlot>,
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
            lookup: HashMap::new(),
            #[cfg(test)]
            match_list_builds: 0,
        }
    }

    /// Return the number of references retained across all active slots.
    #[cfg(test)]
    pub(crate) fn retained_reference_count(&self) -> usize {
        self.slots
            .iter()
            .map(|slot| match slot {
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
    pub(crate) fn push_active_for_test(&mut self, references: Vec<OutlinePlaceholder>) -> PlanSlot {
        let slot = PlanSlot(self.slots.len());
        self.slots.push(SlotPlan::Active { references });
        slot
    }

    /// Register `spec` once and return the slot shared by all its rows.
    pub(crate) fn register(&mut self, spec: &TemplateSpec<'_>) -> PlanSlot {
        let key = (spec.template.to_owned(), spec.field.to_owned());
        if let Some(slot) = self.lookup.get(&key) {
            return *slot;
        }
        let references = find_outline_placeholders(spec.template, self.headers);
        #[cfg(test)]
        {
            self.match_list_builds += 1;
        }
        let slot = PlanSlot(self.slots.len());
        if references.is_empty() {
            self.slots.push(SlotPlan::Inert);
        } else {
            self.slots.push(SlotPlan::Active { references });
        }
        self.lookup.insert(key, slot);
        slot
    }

    /// Render one registered template for a row.
    ///
    /// `row` carries the one-based, header-inclusive row position used in
    /// the width diagnostic. Width is checked before rendering whenever the
    /// template references a declared header; the exact emitted byte length
    /// is then checked before the output buffer is reserved.
    pub(crate) fn render(
        &self,
        slot: PlanSlot,
        spec: &TemplateSpec<'_>,
        row: RowView<'_>,
    ) -> Result<String, SubstitutionFailure> {
        let Some(plan) = self.slots.get(slot.0) else {
            return Err(SubstitutionFailure {
                width_error: None,
                message: format!("outline plan slot {} is not registered", slot.0),
            });
        };
        let SlotPlan::Active { references } = plan else {
            return Ok(spec.template.to_owned());
        };
        let location = RowLocation::new(row.local_row, self.block_ordinal, self.block_line);
        if let Err(width_error) = validate_row_width(row.cells, self.headers.len(), location) {
            return Err(SubstitutionFailure {
                width_error: Some(width_error),
                message: self.context(*spec, row.local_row),
            });
        }
        kernel::render_active(spec.template, references, row.cells, self.headers.len()).map_err(
            |error| SubstitutionFailure {
                width_error: None,
                message: format!(
                    "{}: {}",
                    kernel::describe(&error),
                    self.context(*spec, row.local_row)
                ),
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
    /// Location reported by the shared width validator, when it failed.
    width_error: Option<TokenStream>,
    /// Message ready for one compile-time error otherwise.
    message: String,
}

impl SubstitutionFailure {
    /// Return the diagnostic tokens the expansion should emit.
    pub(crate) fn into_tokens(self) -> TokenStream {
        self.width_error
            .unwrap_or_else(|| diagnostic(&self.message))
    }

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
