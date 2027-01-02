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

mod derive;
pub use derive::{
    Allocation,
    ArityCheck,
    BindingFacts,
    arity_check,
    derive_bindings,
    pattern_binding,
    requested_placeholder,
};

#[cfg(test)]
mod oracle;
#[cfg(test)]
mod oracle_props;
#[cfg(test)]
mod props;
#[cfg(test)]
mod tests;
