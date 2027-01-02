//! Bounded exhaustive checks of the shipped admission function.
//!
//! Invoked with `kani crates/cargo-bdd/src/registry/admission_kani.rs` and
//! compiled into the test build through the parent module's `#[path]` `mod`,
//! so `kani::` calls only appear when the Kani-driver `cfg(kani)` is set. The
//! sequence harness admits up to three
//! dumps, each carrying at most two entries of each kind and a byte cost of at
//! most four, against a limit of at most twelve per category. That bound
//! reaches the exact limit and one over it in every category while keeping the
//! search tractable. The counter-extreme harness checks overflow at
//! `usize::MAX`.

// Kani drives this file as its own crate root, so the production admission
// module is pulled in by path from beside it: the harnesses then exercise the
// shipped `Admission::admit` rather than a copy (the same bridge pattern the
// `harness_borrow` proof root uses).
#[path = "admission.rs"]
mod admission;
use admission::{Admission, AdmissionLimits, DumpCost};

/// A dump with at most two entries of each kind and a small byte cost.
fn small_sym_cost() -> DumpCost {
    DumpCost {
        bytes: kani::any_where(|value: &usize| *value <= 4),
        steps: kani::any_where(|value: &usize| *value <= 2),
        scenarios: kani::any_where(|value: &usize| *value <= 2),
        bypassed_steps: kani::any_where(|value: &usize| *value <= 2),
    }
}

/// A limit capped at the maximum three small dumps can sum to.
fn small_sym_limit() -> usize { kani::any_where(|value: &usize| *value <= 12) }

#[kani::proof]
#[kani::unwind(5)]
fn admission_sequence_matches_model() {
    let limits = AdmissionLimits {
        bytes: small_sym_limit(),
        steps: small_sym_limit(),
        scenarios: small_sym_limit(),
        bypassed_steps: small_sym_limit(),
    };
    let costs = [small_sym_cost(), small_sym_cost(), small_sym_cost()];
    let mut admission = Admission::default();
    let mut totals = [0usize; 4];
    kani::cover!(admission.admit(costs[0], limits).is_err());
    kani::cover!(admission.admit(costs[0], limits).is_ok());

    for cost in costs {
        let proposed = [
            totals[0] + cost.bytes,
            totals[1] + cost.steps,
            totals[2] + cost.scenarios,
            totals[3] + cost.bypassed_steps,
        ];
        let fits = proposed[0] <= limits.bytes
            && proposed[1] <= limits.steps
            && proposed[2] <= limits.scenarios
            && proposed[3] <= limits.bypassed_steps;
        let before = admission;
        match admission.admit(cost, limits) {
            Ok(next) => {
                kani::assert(fits, "accepted a dump beyond the limits");
                admission = next;
                totals = proposed;
            }
            Err(_) => {
                kani::assert(!fits, "refused a dump within the limits");
                kani::assert(
                    admission == before,
                    "a refusal must leave the accepted totals unchanged",
                );
            }
        }
    }
}

#[kani::proof]
#[kani::unwind(6)]
fn overflowing_counter_is_refused() {
    let start: usize = kani::any();
    let added: usize = kani::any();
    let limits = AdmissionLimits {
        bytes: usize::MAX,
        steps: usize::MAX,
        scenarios: usize::MAX,
        bypassed_steps: usize::MAX,
    };
    let first = Admission::default().admit(
        DumpCost {
            bytes: start,
            ..DumpCost::default()
        },
        limits,
    );
    let Ok(admitted) = first else {
        kani::assert(false, "a single value always fits within usize::MAX");
        return;
    };
    let proposed = start.checked_add(added);
    let second = admitted.admit(
        DumpCost {
            bytes: added,
            ..DumpCost::default()
        },
        limits,
    );
    kani::assert(
        second.is_ok() == proposed.is_some(),
        "an overflowing addition must be refused",
    );
    if second.is_err() {
        kani::assert(
            admitted.admit(DumpCost::default(), limits).is_ok(),
            "the accepted totals are unchanged after a refusal",
        );
    }
}
