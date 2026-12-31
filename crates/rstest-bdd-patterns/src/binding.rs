//! Shared parameter-binding facts for step definitions.
//!
//! Both the proc-macro signature classifier and the language-server signature
//! diagnostic decide which pattern placeholder a step-function parameter
//! binds, and which parameters are fixtures or Gherkin arguments instead of
//! placeholder captures. This module owns that pure decision, so the two
//! frontends agree whenever they have equivalent evidence.
//!
//! The decision never sees Rust syntax or LSP types: callers supply one
//! [`ParameterFacts`] per parameter, in source order, and a [`PatternBinding`]
//! built from the shared [`CompiledPattern`](crate::CompiledPattern) projection (the ordered
//! occurrences and distinct names). [`derive_bindings`] reports which
//! placeholder each parameter claims, in order, which placeholders remain
//! unclaimed, and which named placeholder was claimed more than once.
//!
//! # Rules
//!
//! - [`ParameterRole::NamedCapture`] parameters claim the placeholder whose literal name equals the
//!   parameter's binding key: an explicit `#[from(name)]` is kept verbatim, while an identifier has
//!   at most one leading underscore removed through the shared
//!   [`compare_key`](crate::step_pattern::compare_key) rule. Placeholder names themselves are never
//!   normalized, so `{_param}` stays distinct from `{param}`.
//! - [`ParameterRole::Excluded`] parameters never consume a placeholder, even when a placeholder
//!   shares their name.
//! - [`ParameterRole::Bundle`] parameters own every placeholder at once; a named parameter matching
//!   an owned placeholder is a conflict.
//! - A placeholder is claimed at most once; a repeated named claim is reported as a duplicate
//!   instead of binding nothing.

pub mod facts;
pub mod pattern;
pub use facts::{
    ParameterFacts,
    ParameterRole,
    parameter,
    parameter_requests_placeholder,
    role_can_consume,
};
pub use pattern::{BoundPlaceholder, PatternBinding};

/// What one parameter's allocation means for code generation and diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Allocation {
    /// The parameter claims the literal placeholder `name`, matched through
    /// the shared comparison key. Placeholder names are never normalized.
    Placeholder(String),
    /// The parameter owns every placeholder as a `#[step_args]` bundle.
    Bundle,
    /// The parameter claims no placeholder: it is a fixture or Gherkin
    /// argument.
    Unbound,
    /// A named parameter repeats a placeholder already claimed by an earlier
    /// parameter. It binds nothing; the macro reports a duplicate-capture
    /// diagnostic.
    Duplicate(String),
    /// A named parameter matched a placeholder owned by a `#[step_args]`
    /// bundle. The macro rejects this combination.
    BundleConflict(String),
}

/// The derived binding facts for one signature against one pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindingFacts {
    /// One allocation per parameter, in source order.
    allocations: Vec<Allocation>,
    /// Comparison keys of placeholders no parameter claimed, sorted.
    unbound: Vec<String>,
    /// Whether a `#[step_args]` bundle owns the pattern.
    bundle: bool,
    /// Number of placeholder occurrences in the pattern.
    occurrence_count: usize,
}

impl BindingFacts {
    /// The allocation per parameter, in source order.
    pub fn allocations(&self) -> impl Iterator<Item = &Allocation> { self.allocations.iter() }

    /// The allocation for parameter `index`, if the signature has one.
    #[must_use]
    pub fn allocation(&self, index: usize) -> Option<&Allocation> { self.allocations.get(index) }

    /// The number of parameters the signature supplied.
    #[must_use]
    pub fn parameter_count(&self) -> usize { self.allocations.len() }

    /// Comparison keys of placeholders left unclaimed, sorted.
    #[must_use]
    pub fn unbound_placeholders(&self) -> &[String] { &self.unbound }

    /// Whether every placeholder is claimed by a parameter (or by a bundle).
    #[must_use]
    pub fn all_placeholders_claimed(&self) -> bool { self.unbound.is_empty() }

    /// Whether a `#[step_args]` bundle owns the pattern.
    #[must_use]
    pub fn has_bundle(&self) -> bool { self.bundle }

    /// Whether any parameter repeated a claimed placeholder.
    #[must_use]
    pub fn has_duplicate_claims(&self) -> bool {
        self.allocations
            .iter()
            .any(|allocation| matches!(allocation, Allocation::Duplicate(_)))
    }

    /// Whether any parameter collided with a bundle's placeholders.
    #[must_use]
    pub fn has_bundle_conflicts(&self) -> bool {
        self.allocations
            .iter()
            .any(|allocation| matches!(allocation, Allocation::BundleConflict(_)))
    }

    /// The number of parameters that claim a placeholder occurrence under the
    /// exact-count rule the macro applies: each named capture claims one
    /// occurrence, and a bundle claims every occurrence at once. Used to
    /// report the arity the server can prove.
    #[must_use]
    pub fn bound_parameter_count(&self) -> usize {
        self.allocations
            .iter()
            .filter(|allocation| {
                matches!(allocation, Allocation::Placeholder(_) | Allocation::Bundle)
            })
            .count()
    }
}

/// The outcome of checking a derived binding against a pattern's occurrences.
///
/// The macro requires every distinct placeholder to be claimed, but the arity
/// it enforces on named captures is the number of distinct claims: repeated
/// occurrence names such as `{x} and {x}` are satisfied by one parameter named
/// `x`. A `#[step_args]` bundle satisfies every occurrence at once, so its
/// arity is not compared against a parameter count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArityCheck {
    /// The binding satisfies the pattern; no diagnostic is warranted.
    Satisfied,
    /// The binding is provably short: `claimed` distinct placeholders were
    /// claimed (or `occurrence_count` occurrences are unclaimed) and
    /// `required` are needed.
    Mismatch {
        /// Number of placeholder occurrences the pattern declares.
        occurrence_count: usize,
        /// Number of parameters that claim a placeholder.
        claimed_parameters: usize,
        /// Comparison keys no parameter claimed, sorted.
        unclaimed: Vec<String>,
    },
}

/// Check whether a derived binding satisfies the pattern's occurrences.
///
/// A `#[step_args]` bundle always satisfies the pattern (its field-level
/// mapping is checked by the macro, not by arity). Otherwise any unclaimed
/// placeholder key is a provable shortfall, and the pattern is satisfied only
/// when every distinct key is claimed. A repeated occurrence name such as
/// `{x} and {x}` is not a shortfall when `x` is claimed once.
///
/// # Examples
///
/// ```
/// use rstest_bdd_patterns::binding::{
///     ArityCheck,
///     ParameterRole,
///     arity_check,
///     derive_bindings,
///     parameter,
///     pattern_binding,
/// };
///
/// let pattern = pattern_binding("I compare {x} with {x}").expect("valid");
/// let facts = derive_bindings(&pattern, &[parameter("x", ParameterRole::NamedCapture)]);
/// assert_eq!(arity_check(&facts), ArityCheck::Satisfied);
///
/// let short = pattern_binding("I have {count} {colour}").expect("valid");
/// let facts = derive_bindings(&short, &[parameter("count", ParameterRole::NamedCapture)]);
/// assert!(matches!(
///     arity_check(&facts),
///     ArityCheck::Mismatch {
///         claimed_parameters: 1,
///         ..
///     }
/// ));
/// ```
#[must_use]
pub fn arity_check(facts: &BindingFacts) -> ArityCheck {
    if facts.has_bundle() || facts.unbound.is_empty() {
        return ArityCheck::Satisfied;
    }
    ArityCheck::Mismatch {
        occurrence_count: facts.occurrence_count,
        claimed_parameters: facts.bound_parameter_count(),
        unclaimed: facts.unbound.clone(),
    }
}

/// The placeholder name a named parameter requests, when `placeholders`
/// contains it literally.
///
/// This is the single-lookup rule the macro's incremental classifier applies
/// per parameter: an explicit `#[from(name)]` is matched verbatim, while an
/// implicit identifier has at most one leading underscore removed (via the
/// shared comparison rule). Placeholder names are never normalized. Callers
/// holding the full pattern use [`derive_bindings`] instead; this exists so an
/// incremental classifier over a placeholder set queries the same rule without
/// rebuilding a pattern.
///
/// # Examples
///
/// ```
/// use rstest_bdd_patterns::binding::{ParameterRole, parameter, requested_placeholder};
///
/// let facts = parameter("_count", ParameterRole::NamedCapture);
/// let names = ["count"];
/// assert_eq!(
///     requested_placeholder(&facts, &|name| names.iter().any(|known| *known == name)),
///     Some("count".to_owned())
/// );
/// assert_eq!(
///     requested_placeholder(&facts, &|name| name == "_count"),
///     None
/// );
/// ```
#[must_use]
pub fn requested_placeholder(
    facts: &ParameterFacts,
    contains: &dyn Fn(&str) -> bool,
) -> Option<String> {
    if facts.role() != ParameterRole::NamedCapture {
        return None;
    }
    let key = facts.binding_key()?;
    contains(key).then(|| key.to_owned())
}

/// Derive binding facts for a single signature against a pattern.
///
/// Hidden parameters ([`ParameterFacts::unnamed`], whose role is
/// [`ParameterRole::Excluded`]) allocate `Unbound` and never consume a
/// placeholder. See the module documentation for the rule order.
///
/// # Examples
///
/// ```
/// use rstest_bdd_patterns::binding::{
///     Allocation,
///     ParameterRole,
///     derive_bindings,
///     parameter,
///     pattern_binding,
/// };
///
/// let pattern = pattern_binding("a {x} and {y}").expect("valid");
/// let params = [
///     parameter("datatable", ParameterRole::Excluded),
///     parameter("x", ParameterRole::NamedCapture),
/// ];
/// let facts = derive_bindings(&pattern, &params);
/// assert_eq!(facts.unbound_placeholders(), ["y"]);
/// assert_eq!(facts.allocation(0), Some(&Allocation::Unbound));
/// ```
#[must_use]
pub fn derive_bindings(pattern: &PatternBinding, parameters: &[ParameterFacts]) -> BindingFacts {
    let mut claimed: Vec<String> = Vec::new();
    let mut allocations = Vec::with_capacity(parameters.len());
    let mut bundle = false;

    for facts in parameters {
        let allocation = allocate(pattern, facts, &mut claimed, &mut bundle);
        allocations.push(allocation);
    }

    let mut unbound: Vec<String> = pattern
        .keys()
        .filter(|key| !claimed.iter().any(|claimed_key| claimed_key == *key))
        .map(str::to_owned)
        .collect();
    unbound.sort();
    BindingFacts {
        allocations,
        unbound,
        bundle,
        occurrence_count: pattern.occurrence_count(),
    }
}

/// Decide one parameter's allocation and update the claim bookkeeping.
fn allocate(
    pattern: &PatternBinding,
    facts: &ParameterFacts,
    claimed: &mut Vec<String>,
    bundle: &mut bool,
) -> Allocation {
    match facts.role() {
        ParameterRole::Excluded => {
            debug_assert!(!role_can_consume(ParameterRole::Excluded));
            Allocation::Unbound
        }
        ParameterRole::GherkinArgument => {
            // The macro recognizes a reserved Gherkin argument only when the
            // parameter identifier does not literally name a placeholder; the
            // literal hit preempts recognition and binds as a named capture,
            // even after a bundle has claimed the placeholder (the macro then
            // reports the conflict).
            let exact = facts
                .explicit_name()
                .is_none_or(|explicit| pattern.contains_literal(explicit))
                && facts
                    .declared_identifier()
                    .is_some_and(|ident| pattern.contains_literal(ident));
            if !exact {
                return Allocation::Unbound;
            }
            allocate_named(pattern, facts, claimed, *bundle)
        }
        ParameterRole::Bundle => {
            *bundle = true;
            claimed.extend(pattern.keys().map(str::to_owned));
            Allocation::Bundle
        }
        ParameterRole::NamedCapture => allocate_named(pattern, facts, claimed, *bundle),
    }
}

/// Allocate a named capture parameter against the pattern's placeholders.
fn allocate_named(
    pattern: &PatternBinding,
    facts: &ParameterFacts,
    claimed: &mut Vec<String>,
    bundle: bool,
) -> Allocation {
    let Some(key) = facts.binding_key() else {
        return Allocation::Unbound;
    };
    if bundle && pattern.find(key).is_some() {
        return Allocation::BundleConflict(key.to_owned());
    }
    let Some(entry) = pattern.find(key) else {
        return Allocation::Unbound;
    };
    let name = entry.key.clone();
    if claimed.contains(&name) {
        return Allocation::Duplicate(name);
    }
    claimed.push(name.clone());
    Allocation::Placeholder(name)
}

/// Compile `pattern` and build its binding view in one step.
///
/// # Errors
///
/// Returns [`PatternError`](super::PatternError) when the pattern does not
/// compile; callers treat an uncompilable pattern as incomplete evidence.
///
/// # Examples
///
/// ```
/// use rstest_bdd_patterns::binding::pattern_binding;
/// let binding = pattern_binding("hello {name}").expect("valid pattern");
/// assert_eq!(binding.occurrence_count(), 1);
/// ```
pub fn pattern_binding(pattern: &str) -> Result<PatternBinding, super::PatternError> {
    PatternBinding::from_pattern(pattern)
}

#[cfg(test)]
mod oracle;
#[cfg(test)]
mod oracle_props;
#[cfg(test)]
mod tests;
