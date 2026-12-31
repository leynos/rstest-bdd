//! Shared proptest generators and an independent oracle for binding tests.
//!
//! The oracle re-implements the binding rule directly from the issue's
//! decision table, so a mistake in the shared derivation's allocation helpers
//! is rejected by a differently structured reference.

use super::*;

/// The oracle's expected result for one generated derivation case.
pub(super) struct OracleResult {
    /// Allocations in parameter order.
    pub(super) allocations: Vec<Allocation>,
    /// Unclaimed placeholder names, sorted.
    pub(super) unbound: Vec<String>,
    /// Whether any bundle parameter appeared.
    pub(super) has_bundle: bool,
}

/// Independent implementation of the binding rule, written in the natural
/// direct style from the issue's decision table rather than the shared
/// derivation's allocation helper.
pub(super) fn derive(placeholders: &[String], parameters: &[ParameterFacts]) -> OracleResult {
    let mut claimed: Vec<String> = Vec::new();
    let mut allocations = Vec::new();
    let mut has_bundle = false;
    for facts in parameters {
        let allocation = match facts.role() {
            ParameterRole::Excluded => Allocation::Unbound,
            ParameterRole::Bundle => {
                has_bundle = true;
                for name in placeholders {
                    if !claimed.contains(name) {
                        claimed.push(name.clone());
                    }
                }
                Allocation::Bundle
            }
            ParameterRole::GherkinArgument => {
                let ident_ok = facts
                    .declared_identifier()
                    .is_some_and(|name| placeholders.iter().any(|p| p == name));
                let explicit_ok = facts
                    .explicit_name()
                    .is_none_or(|name| placeholders.iter().any(|p| p == name));
                if ident_ok && explicit_ok {
                    named(placeholders, facts, &mut claimed, has_bundle)
                } else {
                    Allocation::Unbound
                }
            }
            ParameterRole::NamedCapture => named(placeholders, facts, &mut claimed, has_bundle),
        };
        allocations.push(allocation);
    }
    let mut unbound: Vec<String> = placeholders
        .iter()
        .filter(|name| !claimed.contains(name))
        .cloned()
        .collect();
    unbound.sort();
    OracleResult {
        allocations,
        unbound,
        has_bundle,
    }
}

/// Normalize an implicit identifier by removing one leading underscore
/// directly, or keep an explicit name verbatim.
fn key(facts: &ParameterFacts) -> Option<&str> {
    if let Some(explicit) = facts.explicit_name() {
        return Some(explicit);
    }
    let ident = facts.declared_identifier()?;
    let mut chars = ident.chars();
    let is_stripped = chars.next() == Some('_');
    Some(if is_stripped { chars.as_str() } else { ident })
}

/// Oracle helper for a named capture claim.
fn named(
    placeholders: &[String],
    facts: &ParameterFacts,
    claimed: &mut Vec<String>,
    has_bundle: bool,
) -> Allocation {
    let Some(found) =
        key(facts).and_then(|key| placeholders.iter().find(|name| name.as_str() == key))
    else {
        return Allocation::Unbound;
    };
    if has_bundle {
        return Allocation::BundleConflict(found.clone());
    }
    if claimed.contains(found) {
        return Allocation::Duplicate(found.clone());
    }
    claimed.push(found.clone());
    Allocation::Placeholder(found.clone())
}
