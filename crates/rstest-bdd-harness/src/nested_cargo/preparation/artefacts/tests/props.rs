//! Property tests for the exact recorded-name comparison.
//!
//! The rule this module checks is a set relation, not a sampled example: a
//! recorded name is missing exactly when the profile no longer holds it. The
//! generated inputs draw from a deliberately small alphabet, so recorded and
//! present lists collide often enough to exercise both the present and absent
//! cases; a broader alphabet would generate almost-disjoint lists and leave
//! the interesting branch nearly unreachable.
//!
//! The oracle is the plain set difference. It does not share the production
//! filter's shape: it first builds the present index, then derives the absent
//! set, and separately checks ordering and multiplicity in the returned list.

use std::collections::BTreeSet;

use proptest::prelude::*;

use super::super::missing_names;

/// One generated name, drawn from a small alphabet so lists overlap.
fn overlapping_name() -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(vec!['a', 'b', '/', '.']), 1..=8)
        .prop_map(|characters| characters.into_iter().collect())
}

proptest! {
    /// The exact-presence rule holds for arbitrary recorded and present lists.
    ///
    /// The returned list must contain exactly the recorded names absent from
    /// the present list, in recorded order, with duplicates preserved. The
    /// three assertions are independent: the set equality fixes membership,
    /// the count fixes multiplicity, and the walk fixes order.
    #[test]
    fn missing_names_is_exactly_the_recorded_names_absent_from_the_profile(
        recorded in prop::collection::vec(overlapping_name(), 0..24),
        present in prop::collection::vec(overlapping_name(), 0..24),
    ) {
        let expected = missing_names(&recorded, &present);
        let present_index: BTreeSet<&str> = present.iter().map(String::as_str).collect();
        let absent_index: BTreeSet<&str> = recorded
            .iter()
            .filter(|name| !present_index.contains(name.as_str()))
            .map(String::as_str)
            .collect();
        let absent_count = recorded
            .iter()
            .filter(|name| !present_index.contains(name.as_str()))
            .count();
        let missing_index: BTreeSet<&str> =
            expected.iter().map(String::as_str).collect();

        prop_assert_eq!(&missing_index, &absent_index);
        prop_assert_eq!(expected.len(), absent_count);
        prop_assert!(
            expected
                .iter()
                .all(|name| !present_index.contains(name.as_str())),
            "a missing name must not be present: {:?}",
            expected
        );

        let mut recorded_names = recorded.iter();
        for name in &expected {
            prop_assert!(
                recorded_names.any(|candidate| candidate == name),
                "the missing list must preserve recorded order and multiplicity: {:?}",
                expected
            );
        }
    }

    /// A name differing only in its metadata hash never satisfies a recorded
    /// name.
    ///
    /// This is the issue's central case: the old predicate accepted the
    /// sibling variant's name as the recorded one's rebuild. Both generated
    /// hashes are sixteen hexadecimal characters, so the names agree on every
    /// part a naming rule could use except the hash.
    #[test]
    fn a_hash_only_difference_never_satisfies_a_recorded_name(
        recorded_hash in "[0-9a-f]{16}",
        present_hash in "[0-9a-f]{16}",
    ) {
        prop_assume!(recorded_hash != present_hash);
        let recorded = vec![format!("deps/libunit-{recorded_hash}.rlib")];
        let present = vec![format!("deps/libunit-{present_hash}.rlib")];
        let missing = missing_names(&recorded, &present);
        prop_assert_eq!(&missing, &recorded);
    }
}
