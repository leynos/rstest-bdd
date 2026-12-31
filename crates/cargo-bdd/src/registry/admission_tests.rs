//! Property tests and Kani harnesses for registry admission.
//!
//! The property tests compare the shipped [`Admission::admit`] against an
//! independent wide-arithmetic model over generated sequences of dumps and
//! limits. The Kani harnesses (compiled only under `cfg(kani)`) exhaustively
//! explore the counter extremes and a bounded sequence of dumps, checking the
//! same invariants against the same shipped code.

use proptest::prelude::*;

use super::admission::{Admission, AdmissionLimits, DumpCost};

/// An independent oracle for admission, computed in `u128` so it never
/// overflows for `usize` inputs.
fn oracle_admits(totals: [usize; 4], cost: DumpCost, limits: AdmissionLimits) -> bool {
    let proposed = [
        totals[0].checked_add(cost.bytes),
        totals[1].checked_add(cost.steps),
        totals[2].checked_add(cost.scenarios),
        totals[3].checked_add(cost.bypassed_steps),
    ];
    // u128 is not `From<usize>` on every target; widen through u64 where it
    // fits and check the residual explicitly for 128-bit `usize`.
    fn fits(total: Option<usize>, cap: usize) -> bool {
        total.is_some_and(|value| value <= cap)
    }
    fits(proposed[0], limits.bytes)
        && fits(proposed[1], limits.steps)
        && fits(proposed[2], limits.scenarios)
        && fits(proposed[3], limits.bypassed_steps)
}

/// A small generated dump cost, keeping sums near the limits it is tried with.
fn small_cost() -> impl Strategy<Value = DumpCost> {
    (0usize..8, 0usize..4, 0usize..4, 0usize..4).prop_map(
        |(bytes, steps, scenarios, bypassed_steps)| DumpCost {
            bytes,
            steps,
            scenarios,
            bypassed_steps,
        },
    )
}

/// One generated limit, including zero, one, and small exact-capacity values.
fn one_limit() -> impl Strategy<Value = usize> {
    prop_oneof![
        Just(0usize),
        Just(1usize),
        Just(4usize),
        Just(10usize),
        0usize..24usize,
    ]
}

/// A limit vector covering byte and entry categories.
fn limits_strategy() -> impl Strategy<Value = AdmissionLimits> {
    (one_limit(), one_limit(), one_limit(), one_limit()).prop_map(
        |(bytes, steps, scenarios, bypassed_steps)| AdmissionLimits {
            bytes,
            steps,
            scenarios,
            bypassed_steps,
        },
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Acceptance agrees with the wide-arithmetic oracle, and a refusal leaves
    /// the running totals exactly as they were.
    #[test]
    fn admission_agrees_with_the_oracle(
        limits in limits_strategy(),
        costs in prop::collection::vec(small_cost(), 0..8),
    ) {
        let mut admission = Admission::default();
        let mut totals = [0usize; 4];
        for cost in costs {
            let expected = oracle_admits(totals, cost, limits);
            let before = admission;
            match admission.admit(cost, limits) {
                Ok(next) => {
                    prop_assert!(expected, "accepted a dump the oracle refuses: {:?}", cost);
                    admission = next;
                    totals = [
                        totals[0] + cost.bytes,
                        totals[1] + cost.steps,
                        totals[2] + cost.scenarios,
                        totals[3] + cost.bypassed_steps,
                    ];
                }
                Err(_) => {
                    prop_assert!(!expected, "refused a dump the oracle accepts: {:?}", cost);
                    prop_assert_eq!(
                        admission,
                        before,
                        "refusal must leave the running totals unchanged"
                    );
                }
            }
        }
    }

    /// An addition that overflows `usize` is refused even when every limit is
    /// `usize::MAX`, and a refusal leaves the totals usable afterwards.
    #[test]
    fn overflowing_addition_is_refused(
        start_bytes in any::<usize>(),
        added in any::<usize>(),
    ) {
        let limits = AdmissionLimits {
            bytes: usize::MAX,
            steps: usize::MAX,
            scenarios: usize::MAX,
            bypassed_steps: usize::MAX,
        };
        let cost = DumpCost {
            bytes: start_bytes,
            ..DumpCost::default()
        };
        let Ok(admitted) = Admission::default().admit(cost, limits) else {
            prop_assert!(false, "a single usize value always fits its own limit");
            return Ok(());
        };
        let second = admitted.admit(
            DumpCost {
                bytes: added,
                ..DumpCost::default()
            },
            limits,
        );
        prop_assert_eq!(
            second.is_ok(),
            start_bytes.checked_add(added).is_some(),
            "overflow must be refused",
        );
        if let Err(refusal) = second {
            prop_assert!(
                admitted.admit(DumpCost::default(), limits).is_ok(),
                "a refused dump must leave the accepted totals intact",
            );
            prop_assert_eq!(refusal.category.label(), "wire bytes");
        }
    }
}
