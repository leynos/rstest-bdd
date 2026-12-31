//! Byte and entry accounting for admitting registry dumps.
//!
//! A registry is assembled from one stdout capture per test binary. Each
//! capture is charged its whole wire length, including JSON framing and any
//! unknown fields, because that is the memory the process had to retain to
//! decode it; unknown fields may also be large. The wire charge is therefore
//! conservative: a dump whose decoded entries are small can still be refused if
//! its full document exceeds the cumulative budget.
//!
//! Admission is a single pure decision: it either checks that the proposed
//! totals fit and returns the new budget, or reports the first category that
//! would exceed its limit without changing anything. The caller commits the
//! entries only once admission has succeeded, so a refusal never leaves a
//! partial registry.
//!
//! All limits are inclusive and every addition is checked, so a total at the
//! exact limit is accepted and any addition that would overflow `usize` is
//! refused even when the limit would otherwise allow it.

/// The counts of one registry dump and the wire bytes it cost.
///
/// Byte units are whole bytes of the accepted stdout. Entry units are decoded
/// records of each kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct DumpCost {
    /// Wire bytes of the dump's stdout.
    pub bytes: usize,
    /// Number of steps in the dump.
    pub steps: usize,
    /// Number of scenarios in the dump.
    pub scenarios: usize,
    /// Number of bypassed steps in the dump.
    pub bypassed_steps: usize,
}

/// Limits against which a [`DumpCost`] is checked.
///
/// Every field is an inclusive maximum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AdmissionLimits {
    /// Maximum cumulative wire bytes across accepted dumps.
    pub bytes: usize,
    /// Maximum cumulative steps across accepted dumps.
    pub steps: usize,
    /// Maximum cumulative scenarios across accepted dumps.
    pub scenarios: usize,
    /// Maximum cumulative bypassed steps across accepted dumps.
    pub bypassed_steps: usize,
}

/// Running totals of everything admitted so far.
///
/// The totals always equal the sum of the admitted dumps' costs; they advance
/// only when [`Admission::admit`] accepts a dump.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Admission {
    /// Cumulative wire bytes admitted.
    bytes: usize,
    /// Cumulative steps admitted.
    steps: usize,
    /// Cumulative scenarios admitted.
    scenarios: usize,
    /// Cumulative bypassed steps admitted.
    bypassed_steps: usize,
}

/// The category of a refused admission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RefusedCategory {
    /// Cumulative wire bytes would exceed the byte budget.
    Bytes,
    /// Cumulative steps would exceed the step budget.
    Steps,
    /// Cumulative scenarios would exceed the scenario budget.
    Scenarios,
    /// Cumulative bypassed steps would exceed the bypassed-step budget.
    BypassedSteps,
}

impl RefusedCategory {
    /// A stable, human-readable name for the refused category.
    #[must_use]
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Bytes => "wire bytes",
            Self::Steps => "steps",
            Self::Scenarios => "scenarios",
            Self::BypassedSteps => "bypassed steps",
        }
    }
}

/// Why a dump was refused, with the bound and the proposed total.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AdmissionRefusal {
    /// The category whose limit would be exceeded.
    pub(crate) category: RefusedCategory,
    /// The limit for that category, inclusive.
    pub(crate) limit: usize,
    /// The total the dump would have produced, or `None` when the sum
    /// overflows `usize`.
    pub(crate) proposed: Option<usize>,
}

impl Admission {
    /// The running totals as a cost record, for tests and diagnostics.
    #[must_use]
    #[cfg(test)]
    pub(crate) const fn totals(self) -> DumpCost {
        DumpCost {
            bytes: self.bytes,
            steps: self.steps,
            scenarios: self.scenarios,
            bypassed_steps: self.bypassed_steps,
        }
    }

    /// Attempt to admit a dump, returning the advanced totals or a refusal.
    ///
    /// The check is all-or-nothing: the returned totals are a fresh value and
    /// the receiver is untouched, so a refusal leaves accepted totals exactly
    /// as they were. Every addition is checked, so an overflow is refused as
    /// exceeding the limit rather than wrapping.
    ///
    /// # Errors
    ///
    /// Returns the first category (bytes, then steps, scenarios, bypassed
    /// steps) whose proposed total would exceed its limit or overflow.
    pub(crate) fn admit(
        self,
        cost: DumpCost,
        limits: AdmissionLimits,
    ) -> std::result::Result<Self, AdmissionRefusal> {
        let bytes = self.bytes.checked_add(cost.bytes);
        let steps = self.steps.checked_add(cost.steps);
        let scenarios = self.scenarios.checked_add(cost.scenarios);
        let bypassed_steps = self.bypassed_steps.checked_add(cost.bypassed_steps);
        let candidate = Self {
            bytes: bytes.unwrap_or(self.bytes),
            steps: steps.unwrap_or(self.steps),
            scenarios: scenarios.unwrap_or(self.scenarios),
            bypassed_steps: bypassed_steps.unwrap_or(self.bypassed_steps),
        };
        let checks = [
            (bytes, limits.bytes, RefusedCategory::Bytes),
            (steps, limits.steps, RefusedCategory::Steps),
            (scenarios, limits.scenarios, RefusedCategory::Scenarios),
            (
                bypassed_steps,
                limits.bypassed_steps,
                RefusedCategory::BypassedSteps,
            ),
        ];
        for (proposed, limit, category) in checks {
            if let Some(refusal) = refusal(proposed, limit, category) {
                return Err(refusal);
            }
        }
        Ok(candidate)
    }
}

/// Build a refusal when `proposed` either overflows or exceeds `limit`.
fn refusal(
    proposed: Option<usize>,
    limit: usize,
    category: RefusedCategory,
) -> Option<AdmissionRefusal> {
    match proposed {
        Some(total) if total <= limit => None,
        _ => Some(AdmissionRefusal {
            category,
            limit,
            proposed,
        }),
    }
}
