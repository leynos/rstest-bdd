//! Occurrence projection helpers built on the step-pattern token kernel.
//!
//! These definitions are dependency-free so the Verus proof root can import
//! them through the kernel module; the compiled pattern re-exports the
//! occurrence type under its established public path.

use super::{PlaceholderOccurrence, Token};

/// Build the ordered occurrences and distinct names from lexed tokens.
///
/// Every placeholder token contributes one occurrence in source order, with
/// its name, optional hint and byte span. Duplicate names keep their own
/// occurrence, and the distinct list records each name at its first
/// occurrence.
pub(crate) fn project_occurrences(tokens: &[Token]) -> (Vec<PlaceholderOccurrence>, Vec<String>) {
    let mut occurrences: Vec<PlaceholderOccurrence> = Vec::with_capacity(tokens.len());
    let mut distinct: Vec<String> = Vec::new();
    let mut index: usize = 0;
    while index < tokens.len() {
        let Some(token) = tokens.get(index) else {
            index += 1;
            continue;
        };
        if let Token::Placeholder {
            start,
            end,
            name,
            hint,
        } = token
        {
            if !name_is_recorded(&distinct, name.as_str()) {
                distinct.push(name.clone());
            }
            let occ = PlaceholderOccurrence {
                name: name.clone(),
                hint: hint.clone(),
                start: *start,
                end: *end,
            };
            occurrences.push(occ);
        }
        index += 1;
    }
    (occurrences, distinct)
}

/// Return whether `name` already appears in `names`.
fn name_is_recorded(names: &[String], name: &str) -> bool {
    let mut index: usize = 0;
    while index < names.len() {
        let Some(existing) = names.get(index) else {
            index += 1;
            continue;
        };
        if existing.as_str() == name {
            return true;
        }
        index += 1;
    }
    false
}
