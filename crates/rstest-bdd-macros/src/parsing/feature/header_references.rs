//! Whether Scenario Outline text names a declared Examples header.
//!
//! The outline assembler asks these predicates to decide whether the steps and
//! title need per-row substitution. Each block owns its headers, so both checks
//! take the union across blocks while substitution later resolves each row
//! against its own block. Undeclared angle-bracket text is literal (ADR-0038)
//! and does not select substitution.

use super::{ParsedStep, ScenarioData};
use crate::parsing::examples::ExampleTable;

impl ScenarioData {
    /// Returns whether the scenario title or any step content references a
    /// header declared by one of its Examples blocks.
    pub(crate) fn references_example_headers(&self) -> bool {
        let Some(examples) = self.examples.as_ref() else {
            return false;
        };
        examples.references_header_in(&self.name)
            || steps_reference_any_headers(&self.steps, examples)
    }
}

/// Returns whether any step text, `DocString`, or data-table cell references a
/// header declared by one of the Examples blocks.
///
/// Each block owns its headers, so the check covers their union while
/// substitution later resolves each row against its own block. Undeclared
/// angle-bracket text is literal (ADR-0038) and does not select substitution.
pub(crate) fn steps_reference_any_headers(steps: &[ParsedStep], examples: &ExampleTable) -> bool {
    steps.iter().any(|step| {
        examples.references_header_in(&step.text)
            || step
                .docstring
                .as_deref()
                .is_some_and(|docstring| examples.references_header_in(docstring))
            || step.table.as_ref().is_some_and(|table| {
                table
                    .iter()
                    .any(|row| row.iter().any(|cell| examples.references_header_in(cell)))
            })
    })
}
