//! Resolve the consumer's `rstest` package for generated test attributes.
//!
//! `rstest` is the consumer's dependency, not this crate's. Every generated
//! scenario test carries an `rstest` attribute, so the path must name the
//! package as the consuming manifest does: a dependency renamed in `Cargo.toml`
//! must be addressed by that name, and a consumer that omitted it must receive
//! a diagnostic naming the missing dependency rather than the bare
//! `unresolved import rstest` produced by code the consumer never wrote.
//!
//! Cargo state is read through an injected [`CrateResolver`]. Production uses
//! the `proc_macro_crate` reader; unit tests inject renamed, missing, and
//! unreadable answers without a manifest. Resolution itself has no test-only
//! fallback: an unanswered read is a value the boundary reports.

use proc_macro2::{Ident, Span, TokenStream as TokenStream2};
use quote::quote;

use super::{CrateResolver, ResolveError};

/// The package whose attribute macro decorates every generated scenario test.
pub(crate) const RSTEST_PACKAGE: &str = "rstest";

/// Cargo's answer about the consumer's `rstest` dependency.
#[derive(Clone, Debug)]
pub(crate) enum RstestResolution {
    /// The dependency resolves to this crate root.
    Resolved(Ident),
    /// The consuming crate does not declare `rstest` as a dependency.
    Missing,
    /// Cargo state could not be read at all.
    Unreadable(ResolveError),
}

impl RstestResolution {
    /// Read the consumer's answer through `resolver`.
    ///
    /// # Examples
    ///
    /// ```rust,ignore
    /// let resolution = RstestResolution::read(default_resolver());
    /// assert!(matches!(resolution, RstestResolution::Resolved(_)));
    /// ```
    pub(crate) fn read(resolver: &dyn CrateResolver) -> Self {
        match resolver.resolved_root(RSTEST_PACKAGE) {
            Ok(Some(root)) => Self::Resolved(root),
            Ok(None) => Self::Missing,
            Err(error) => Self::Unreadable(error),
        }
    }

    /// The crate root generated code must address.
    ///
    /// An unanswered read falls back to the canonical name so generation stays
    /// total: the boundary reports the failure and discards the tokens, exactly
    /// as it does for every other unresolved path.
    pub(crate) fn root_or_canonical(&self) -> Ident {
        match self {
            Self::Resolved(root) => root.clone(),
            Self::Missing | Self::Unreadable(_) => canonical_root(),
        }
    }

    /// The attribute generated tests carry.
    ///
    /// The path stays relative on purpose: `#[rstest::rstest]` is what the
    /// generated code emitted before resolution, and a renamed root is also a
    /// valid first segment in a relative attribute path.
    pub(crate) fn attribute(&self) -> TokenStream2 {
        let root = self.root_or_canonical();
        quote! { #[#root::rstest] }
    }
}

/// The canonical crate root, used when no answer is available.
fn canonical_root() -> Ident { Ident::new(RSTEST_PACKAGE, Span::call_site()) }
