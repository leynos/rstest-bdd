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
    let mut walk = Walk::new(placeholders);
    let allocations = parameters
        .iter()
        .map(|facts| walk.allocate(facts))
        .collect();
    let unbound = walk.unbound();
    OracleResult {
        allocations,
        unbound,
        has_bundle: walk.state.has_bundle,
    }
}

/// A parameter walk carrying the placeholder list and claim bookkeeping.
struct Walk<'a> {
    /// Literal placeholder names from the pattern.
    placeholders: &'a [String],
    /// Claim bookkeeping for parameters seen so far.
    state: ClaimState,
}

impl<'a> Walk<'a> {
    /// Start a walk over `placeholders` with no claims.
    fn new(placeholders: &'a [String]) -> Self {
        Self {
            placeholders,
            state: ClaimState::default(),
        }
    }

    /// Allocate one parameter by its role, updating the claim bookkeeping.
    fn allocate(&mut self, facts: &ParameterFacts) -> Allocation {
        match facts.role() {
            ParameterRole::Excluded => Allocation::Unbound,
            ParameterRole::Bundle => self.claim_bundle(),
            ParameterRole::GherkinArgument => self.gherkin(facts),
            ParameterRole::NamedCapture => self.named(facts),
        }
    }

    /// Let a bundle claim every placeholder at once.
    fn claim_bundle(&mut self) -> Allocation {
        self.state.has_bundle = true;
        for name in self.placeholders {
            if !self.state.claimed.contains(name) {
                self.state.claimed.push(name.clone());
            }
        }
        Allocation::Bundle
    }

    /// Bind a Gherkin argument only when its literal identifier names a
    /// placeholder.
    fn gherkin(&mut self, facts: &ParameterFacts) -> Allocation {
        let ident_ok = facts
            .declared_identifier()
            .is_some_and(|name| self.is_placeholder(name));
        let explicit_ok = facts
            .explicit_name()
            .is_none_or(|name| self.is_placeholder(name));
        if ident_ok && explicit_ok {
            self.named(facts)
        } else {
            Allocation::Unbound
        }
    }

    /// Whether `name` is one of the pattern's literal placeholder names.
    fn is_placeholder(&self, name: &str) -> bool {
        self.placeholders
            .iter()
            .any(|placeholder| placeholder.as_str() == name)
    }

    /// Claim a named capture parameter against the pattern's placeholders.
    fn named(&mut self, facts: &ParameterFacts) -> Allocation {
        let Some(found) =
            key(facts).and_then(|key| self.placeholders.iter().find(|name| name.as_str() == key))
        else {
            return Allocation::Unbound;
        };
        if self.state.has_bundle {
            return Allocation::BundleConflict(found.clone());
        }
        if self.state.claimed.contains(found) {
            return Allocation::Duplicate(found.clone());
        }
        self.state.claimed.push(found.clone());
        Allocation::Placeholder(found.clone())
    }

    /// Return the sorted placeholder names left unclaimed.
    fn unbound(&self) -> Vec<String> {
        let mut unbound: Vec<String> = self
            .placeholders
            .iter()
            .filter(|name| !self.state.claimed.contains(name))
            .cloned()
            .collect();
        unbound.sort();
        unbound
    }
}

/// Claim bookkeeping maintained while the oracle walks the parameters.
#[derive(Default)]
struct ClaimState {
    /// Placeholder names already claimed by an earlier parameter.
    claimed: Vec<String>,
    /// Whether a `#[step_args]` bundle appeared.
    has_bundle: bool,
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
