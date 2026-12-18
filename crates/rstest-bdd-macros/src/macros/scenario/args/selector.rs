//! Selector arguments for `#[scenario]`: `index`, `name`, and their conflicts.
//!
//! The parser keeps both selector spellings in one [`ScenarioSelector`] so a
//! conflict can be reported on both sides at once. The conflict arithmetic
//! lives in its own module, leaving `args.rs` to the argument list itself.

use proc_macro2::Span;
use syn::{LitInt, LitStr};

/// How a `#[scenario]` binds a specific scenario from its feature file.
pub(in crate::macros::scenario) enum ScenarioSelector {
    /// Select the scenario at a zero-based index.
    Index {
        /// Zero-based scenario index.
        value: usize,
        /// Source span of the index argument.
        span: Span,
    },
    /// Select the scenario whose name matches.
    Name {
        /// Scenario name selected by the argument.
        value: String,
        /// Source span of the name argument.
        span: Span,
    },
}

/// One parsed selector argument, before conflict checking.
pub(super) enum SelectorArg<'a> {
    /// A parsed `index` argument.
    Index(&'a LitInt),
    /// A parsed `name` argument.
    Name(&'a LitStr),
}

impl SelectorArg<'_> {
    /// The selector spelling this argument used.
    fn kind(&self) -> SelectorKind {
        match self {
            Self::Index(_) => SelectorKind::Index,
            Self::Name(_) => SelectorKind::Name,
        }
    }

    /// The source span of this argument's literal.
    fn span(&self) -> Span {
        match self {
            Self::Index(i) => i.span(),
            Self::Name(lit) => lit.span(),
        }
    }

    /// Convert the argument into its parsed selector.
    fn into_selector(self) -> syn::Result<ScenarioSelector> {
        match self {
            Self::Index(i) => Ok(ScenarioSelector::Index {
                value: i.base10_parse()?,
                span: i.span(),
            }),
            Self::Name(lit) => Ok(ScenarioSelector::Name {
                value: lit.value(),
                span: lit.span(),
            }),
        }
    }
}

/// Set the scenario selector, rejecting a repeat or a conflicting spelling.
pub(super) fn set_selector(
    selector: &mut Option<ScenarioSelector>,
    arg: SelectorArg<'_>,
) -> syn::Result<()> {
    if let Some(existing) = selector {
        return Err(selector_conflict_error(existing, arg.kind(), arg.span()));
    }
    *selector = Some(arg.into_selector()?);
    Ok(())
}

/// Which selector spelling a repeated selector argument used.
enum SelectorKind {
    /// A second `index` argument.
    Index,
    /// A second `name` argument.
    Name,
}

/// Data needed to report one side of a selector conflict.
#[derive(Clone, Copy)]
struct SelectorConflict {
    /// Source span of this selector argument.
    span: Span,
    /// User-facing label for this selector argument.
    label: &'static str,
}

impl SelectorConflict {
    /// Create a selector conflict side from its source span and label.
    fn new(span: Span, label: &'static str) -> Self { Self { span, label } }

    /// Build this side's selector-conflict diagnostic message.
    fn message(self, other: Self) -> String {
        let guidance = if self.label == "name" {
            "; choose one selector"
        } else {
            ""
        };
        format!(
            "`{}` cannot be combined with `{}`{guidance}",
            self.label, other.label
        )
    }
}

/// Combine selector-conflict diagnostics for the new and existing arguments.
fn combined_conflict_error(new: SelectorConflict, existing: SelectorConflict) -> syn::Error {
    let mut error = syn::Error::new(new.span, new.message(existing));
    error.combine(syn::Error::new(existing.span, existing.message(new)));
    error
}

/// Report a repeated selector or an `index`/`name` conflict.
fn selector_conflict_error(
    existing: &ScenarioSelector,
    new_kind: SelectorKind,
    new_span: Span,
) -> syn::Error {
    match (existing, new_kind) {
        (ScenarioSelector::Index { .. }, SelectorKind::Index) => {
            syn::Error::new(new_span, "duplicate `index` argument")
        }
        (ScenarioSelector::Name { .. }, SelectorKind::Name) => {
            syn::Error::new(new_span, "duplicate `name` argument")
        }
        (ScenarioSelector::Index { span, .. }, SelectorKind::Name) => combined_conflict_error(
            SelectorConflict::new(new_span, "name"),
            SelectorConflict::new(*span, "index"),
        ),
        (ScenarioSelector::Name { span, .. }, SelectorKind::Index) => combined_conflict_error(
            SelectorConflict::new(new_span, "index"),
            SelectorConflict::new(*span, "name"),
        ),
    }
}
