//! Parameter facts and roles used by the binding-facts derivation.
//!
//! A frontend describes each step-function parameter with a [`ParameterFacts`]:
//! its identifier, an optional explicit `#[from(name)]` override, and its
//! [`ParameterRole`]. The binding derivation then decides which placeholders
//! the parameters claim.

pub(super) use crate::step_pattern::compare_key;

/// Decide whether a parameter name requests a placeholder named `placeholder`.
///
/// The parameter side is normalized once through the shared
/// [`compare_key`] rule (an explicit `#[from(name)]` is kept verbatim); the
/// placeholder name is matched literally and never rewritten, so `{_param}`
/// stays distinct from `{param}`.
///
/// # Examples
///
/// ```
/// use rstest_bdd_patterns::binding::parameter_requests_placeholder;
/// assert!(
///     parameter_requests_placeholder("_param", None, "param"),
///     "one leading underscore is removed before comparison"
/// );
/// assert!(
///     !parameter_requests_placeholder("__param", None, "param"),
///     "a double underscore keeps one underscore"
/// );
/// assert!(
///     parameter_requests_placeholder("renamed", Some("param"), "param"),
///     "an explicit name is matched verbatim"
/// );
/// ```
#[must_use]
pub fn parameter_requests_placeholder(
    ident: &str,
    explicit_name: Option<&str>,
    placeholder: &str,
) -> bool {
    let key = explicit_name.map_or_else(|| compare_key(ident), |name| name);
    key == placeholder
}

/// How a step-function parameter participates in placeholder binding.
///
/// The variants mirror the macro's extraction pipeline without naming any
/// `syn` type, so the language server can classify a parameter from the same
/// facts it has indexed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParameterRole {
    /// A parameter that may bind a named capture: the terminal fixture/step
    /// classifier and a plain `#[from(name)]` parameter. A bare `#[from]`
    /// behaves like an un-annotated identifier.
    NamedCapture,
    /// A parameter that never consumes a placeholder: a harness context or
    /// extractor, or any other argument the pattern cannot supply.
    Excluded,
    /// A Gherkin argument (a `DataTable` or `DocString`). It consumes no
    /// placeholder unless its identifier literally names one, which preempts
    /// the reserved-argument recognition in the macro's signature classifier.
    GherkinArgument,
    /// A `#[step_args]` bundle that owns every placeholder at once.
    Bundle,
}

/// Whether a parameter with this role may ever consume a placeholder.
///
/// Only [`ParameterRole::Excluded`] returns `false`: harness context and
/// extractor parameters never bind a pattern capture. The derivation consults
/// this predicate before its per-role allocation, so an excluded parameter
/// cannot reach a claim branch even when its name matches a placeholder.
///
/// # Examples
///
/// ```
/// use rstest_bdd_patterns::binding::{ParameterRole, role_can_consume};
/// assert!(
///     !role_can_consume(ParameterRole::Excluded),
///     "excluded roles never consume a placeholder"
/// );
/// assert!(
///     role_can_consume(ParameterRole::NamedCapture),
///     "named captures may consume a placeholder"
/// );
/// ```
#[must_use]
pub const fn role_can_consume(role: ParameterRole) -> bool {
    !matches!(role, ParameterRole::Excluded)
}

/// Facts about one step-function parameter, in source order.
///
/// `explicit_name` is the `#[from(name)]` override when the parameter supplied
/// one; without it, the identifier is normalized by [`compare_key`]. A
/// parameter with neither (a wildcard, a receiver, or an unparsed pattern)
/// cannot bind any placeholder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParameterFacts {
    /// The identifier, when the parameter has one.
    identifier: Option<String>,
    /// The explicit `#[from(name)]` spelling, when the parameter supplied one.
    explicit_name: Option<String>,
    /// The parameter's role in the extraction pipeline.
    role: ParameterRole,
}

impl ParameterFacts {
    /// Build facts for a parameter named by its identifier.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd_patterns::binding::{ParameterFacts, ParameterRole};
    /// let facts = ParameterFacts::identifier("_count").with_role(ParameterRole::NamedCapture);
    /// assert_eq!(
    ///     facts.binding_key(),
    ///     Some("count"),
    ///     "one leading underscore is removed from the identifier"
    /// );
    /// ```
    #[must_use]
    pub fn identifier(ident: impl Into<String>) -> Self {
        Self {
            identifier: Some(ident.into()),
            explicit_name: None,
            role: ParameterRole::NamedCapture,
        }
    }

    /// Build facts for a parameter the caller could not name, such as a
    /// wildcard, a receiver, or a pattern the classifier rejected.
    #[must_use]
    pub fn unnamed() -> Self {
        Self {
            identifier: None,
            explicit_name: None,
            role: ParameterRole::Excluded,
        }
    }

    /// Set the parameter's role.
    #[must_use]
    pub fn with_role(mut self, role: ParameterRole) -> Self {
        self.role = role;
        self
    }

    /// Supply an explicit `#[from(name)]` override, matched verbatim.
    #[must_use]
    pub fn with_explicit_name(mut self, name: impl Into<String>) -> Self {
        self.explicit_name = Some(name.into());
        self
    }

    /// The parameter's role.
    #[must_use]
    pub fn role(&self) -> ParameterRole { self.role }

    /// The parameter's identifier as written, without normalization.
    ///
    /// Used to decide whether the identifier literally names a placeholder,
    /// which is the macro's exact-name short-circuit before reserved Gherkin
    /// argument recognition.
    #[must_use]
    pub fn declared_identifier(&self) -> Option<&str> { self.identifier.as_deref() }

    /// The explicit `#[from(name)]` override, when the parameter supplied one.
    #[must_use]
    pub fn explicit_name(&self) -> Option<&str> { self.explicit_name.as_deref() }

    /// The name the parameter requests, after normalization.
    ///
    /// An explicit `#[from(name)]` is kept verbatim, matching the macro's
    /// exactness contract; otherwise the identifier has at most one leading
    /// underscore removed through the shared comparison rule.
    #[must_use]
    pub fn binding_key(&self) -> Option<&str> {
        if let Some(explicit) = &self.explicit_name {
            return Some(explicit.as_str());
        }
        self.identifier.as_deref().map(compare_key)
    }

    /// Whether this parameter requests a placeholder named `placeholder`.
    ///
    /// An explicit `#[from(name)]` is matched verbatim; an implicit identifier
    /// is normalized through the shared comparison rule first. The placeholder
    /// name is never rewritten.
    #[must_use]
    pub fn requests(&self, placeholder: &str) -> bool {
        self.binding_key().is_some_and(|key| key == placeholder)
    }
}

/// Convenience constructor for a named parameter with a role.
///
/// # Examples
///
/// ```
/// use rstest_bdd_patterns::binding::{ParameterRole, parameter};
/// let facts = parameter("_count", ParameterRole::NamedCapture);
/// assert_eq!(
///     facts.binding_key(),
///     Some("count"),
///     "one leading underscore is removed from the parameter key"
/// );
/// ```
#[must_use]
pub fn parameter(ident: impl Into<String>, role: ParameterRole) -> ParameterFacts {
    ParameterFacts::identifier(ident).with_role(role)
}
