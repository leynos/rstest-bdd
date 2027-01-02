//! Shared deterministic collision allocation for generated names.
//!
//! Two procedural-macro paths mint names that must stay unique and stable:
//! `scenarios!` turns feature files into test function identifiers, and
//! Scenario Outline extraction turns Examples rows into rstest case labels.
//! Both used to carry a private first-free loop, one restarting its suffix
//! search at `1` on every probe and one remembering a per-stem suffix cursor.
//!
//! This module owns the single allocator both paths now share. Its state is
//! the set of names already used and a monotone per-stem suffix cursor, so an
//! allocation never rescans suffixes an earlier allocation for the same stem
//! has already probed. The scenario and outline-row namespaces remain separate
//! allocations; the initial suffix and the derivation of the stem from the
//! caller's raw base are supplied by thin adapters ([`ScenarioNameAllocator`]
//! and [`OutlineRowNameAllocator`]).
//!
//! Exhaustion is explicit: a counter never wraps. When the suffix search
//! reaches the eligible bound without finding a free name, allocation returns
//! [`NameAllocationError::Exhausted`] and records the stem as terminally
//! exhausted, so later requests for that stem probe no candidate again. The
//! used-name set and every other stem's cursor are unchanged by that call.

mod kernel;

pub(crate) use kernel::{NameAllocationError, NameAllocator, new_allocator};

/// Namespace adapter for `scenarios!` test function identifiers.
///
/// Scenario identifiers keep the sanitized feature stem verbatim and start
/// their numeric suffix search at `_1`, so a collision with
/// `billing_late_pay` is resolved as `billing_late_pay_1`.
#[derive(Debug)]
pub(crate) struct ScenarioNameAllocator {
    /// Shared first-free allocator in the scenario namespace.
    inner: NameAllocator,
}

impl Default for ScenarioNameAllocator {
    fn default() -> Self {
        Self {
            inner: new_allocator(1, usize::MAX),
        }
    }
}

impl ScenarioNameAllocator {
    /// Create an empty scenario namespace.
    ///
    /// Production scenarios use the full `usize::MAX` suffix ceiling; tests
    /// and bounded harnesses can pass a smaller bound to reach exhaustion.
    ///
    /// # Examples
    ///
    /// ```rust,ignore
    /// let mut names = ScenarioNameAllocator::with_max_suffix(usize::MAX);
    /// assert_eq!(
    ///     names.allocate("billing_pay").expect("first name is free"),
    ///     "billing_pay",
    ///     "the first scenario keeps the sanitized base unchanged",
    /// );
    /// assert_eq!(
    ///     names.allocate("billing_pay").expect("suffix is free"),
    ///     "billing_pay_1",
    ///     "the scenario collision starts the numeric suffix at _1",
    /// );
    /// ```
    pub(crate) fn new() -> Self { Self::with_max_suffix(usize::MAX) }

    /// Create an empty scenario namespace whose eligible suffix range is
    /// `[1, max_suffix]`.
    pub(crate) fn with_max_suffix(max_suffix: usize) -> Self {
        Self {
            inner: new_allocator(1, max_suffix),
        }
    }

    /// Allocate the next scenario identifier for a sanitized base name.
    ///
    /// # Errors
    ///
    /// Returns [`NameAllocationError::Exhausted`] when every suffix from the
    /// per-stem cursor through `usize::MAX` is already used.
    pub(crate) fn allocate(&mut self, base: &str) -> Result<String, NameAllocationError> {
        self.inner.allocate(base, base)
    }

    /// Whether no name has been reserved in this namespace yet.
    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool { self.inner.is_empty() }

    /// Inclusive suffix ceiling configured for this adapter.
    #[cfg(test)]
    pub(crate) fn max_suffix(&self) -> usize { self.inner.max_suffix }

    /// Number of candidate names probed by this adapter's allocations.
    #[cfg(test)]
    pub(crate) fn probe_count(&self) -> usize { self.inner.probes }

    /// Number of raw-base membership checks performed by this adapter.
    #[cfg(test)]
    pub(crate) fn base_probe_count(&self) -> usize { self.inner.base_probes }
}

#[cfg(test)]
mod adapter_tests;
#[cfg(test)]
pub(crate) mod alloc_counter;
#[cfg(test)]
mod isolated_measurements;
#[cfg(test)]
mod measurements;
#[cfg(test)]
mod mixed_measurements;
#[cfg(test)]
mod oracle;
#[cfg(test)]
mod probe_measurements;
#[cfg(test)]
mod terminal_exhaustion_tests;
#[cfg(test)]
mod tests;

/// Namespace adapter for Scenario Outline row case labels.
///
/// Row labels keep the sanitization and keyword conventions of
/// [`crate::parsing::case_names::row_label`]. When a label collides, the
/// numeric suffix starts at `_2` and is appended to the base with any
/// trailing keyword underscore removed, so `type_` collides as `type_2` and
/// `same` as `same_2`.
#[derive(Debug)]
pub(crate) struct OutlineRowNameAllocator {
    /// Shared first-free allocator in the outline-row namespace.
    inner: NameAllocator,
}

impl Default for OutlineRowNameAllocator {
    fn default() -> Self {
        Self {
            inner: new_allocator(2, usize::MAX),
        }
    }
}

impl OutlineRowNameAllocator {
    /// Create an empty outline-row namespace whose eligible suffix range is
    /// `[2, max_suffix]`.
    ///
    /// Production rows use [`Default`] with the full `usize::MAX` suffix
    /// ceiling; tests and bounded harnesses pass a smaller bound to reach
    /// exhaustion.
    ///
    /// # Examples
    ///
    /// ```rust,ignore
    /// let mut names = OutlineRowNameAllocator::with_max_suffix(usize::MAX);
    /// assert_eq!(
    ///     names.allocate("same").expect("first label is free"),
    ///     "same",
    ///     "the first row keeps the label unchanged",
    /// );
    /// assert_eq!(
    ///     names.allocate("same").expect("suffix is free"),
    ///     "same_2",
    ///     "the outline collision starts the numeric suffix at _2",
    /// );
    /// ```
    #[cfg(test)]
    pub(crate) fn with_max_suffix(max_suffix: usize) -> Self {
        Self {
            inner: new_allocator(2, max_suffix),
        }
    }

    /// Allocate the next outline case label for a row label.
    ///
    /// # Errors
    ///
    /// Returns [`NameAllocationError::Exhausted`] when every suffix from the
    /// per-stem cursor through `usize::MAX` is already used.
    pub(crate) fn allocate(&mut self, label: &str) -> Result<String, NameAllocationError> {
        let stem = outline_stem(label);
        self.inner.allocate(label, stem)
    }

    /// Number of candidate names probed by this adapter's allocations.
    #[cfg(test)]
    pub(crate) fn probe_count(&self) -> usize { self.inner.probes }

    /// Number of raw-base membership checks performed by this adapter.
    #[cfg(test)]
    pub(crate) fn base_probe_count(&self) -> usize { self.inner.base_probes }

    /// Inclusive suffix ceiling configured for this adapter.
    #[cfg(test)]
    pub(crate) fn max_suffix(&self) -> usize { self.inner.max_suffix }
}

/// Derive the collision stem for an outline row label.
///
/// Drops the keyword's trailing underscore so the appended suffix cannot form
/// a doubled underscore (`type__2`).
fn outline_stem(label: &str) -> &str { label.trim_end_matches('_') }
