//! Property and non-vacuity checks for the compile-time decision (P1).
//!
//! The property test compares the classifier with the oracle on generated
//! signatures of length zero to sixteen. The explicit cases and the tally test
//! pin the shapes a uniform draw reaches rarely: a conflict beyond the eighth
//! parameter and a conflict separated from its witness by several ordinary
//! parameters.

use std::cell::Cell;

use proptest::{
    prelude::*,
    test_runner::{Config, RngAlgorithm, TestRng, TestRunner},
};

use super::{
    oracle::oracle,
    signature_model::{LETTERS, Letter, is_rendered, verify},
};

/// Strategy generating one letter.
fn letter() -> impl Strategy<Value = Letter> { proptest::sample::select(LETTERS.to_vec()) }

/// Letters that neither conflict with a shared request nor exclude a later one.
const SHARED_OR_NONE: [Letter; 7] = [
    Letter::Harness,
    Letter::HarnessElided,
    Letter::MarkerShared,
    Letter::MarkerOwned,
    Letter::LegacyShared,
    Letter::LegacyOwned,
    Letter::Ordinary,
];

/// Exclusive letters that may follow a compatible prefix, without the
/// parameter-named letter (which can appear only once per signature).
const EXCLUSIVE: [Letter; 3] = [
    Letter::HarnessMut,
    Letter::MarkerExclusive,
    Letter::LegacyExclusive,
];

/// Letters that contribute no harness request.
const NONE: [Letter; 2] = [Letter::Ordinary, Letter::OptOut];

/// A compatible prefix of at least eight parameters, then an exclusive one.
fn far_conflict() -> impl Strategy<Value = Vec<Letter>> {
    (
        proptest::collection::vec(proptest::sample::select(SHARED_OR_NONE.to_vec()), 8..=12),
        proptest::sample::select(EXCLUSIVE.to_vec()),
    )
        .prop_map(|(mut letters, tail)| {
            letters.push(tail);
            letters
        })
}

/// An exclusive request, at least three ordinary parameters, then a shared one.
fn separated_conflict() -> impl Strategy<Value = Vec<Letter>> {
    (
        proptest::sample::select(EXCLUSIVE.to_vec()),
        proptest::collection::vec(proptest::sample::select(NONE.to_vec()), 3..=6),
        proptest::sample::select(SHARED_OR_NONE.to_vec()),
    )
        .prop_map(|(first, mut between, last)| {
            let mut letters = vec![first];
            letters.append(&mut between);
            letters.push(last);
            letters
        })
}

/// The generated sample: uniform signatures plus targeted far and separated
/// conflicts.
///
/// The property and the tally share this strategy so both classify the same
/// mix; a narrowed arm cannot make the tally pass while the property stops
/// reaching a shape.
fn signature_strategy() -> impl Strategy<Value = Vec<Letter>> {
    prop_oneof![
        8 => proptest::collection::vec(letter(), 0..=16),
        1 => far_conflict(),
        1 => separated_conflict(),
    ]
}

proptest! {
    #[test]
    fn classifier_matches_the_oracle_on_generated_signatures(letters in signature_strategy()) {
        prop_assume!(is_rendered(&letters));
        if let Err(report) = verify(&letters) {
            prop_assert!(false, "{report}");
        }
    }
}

#[test]
fn a_conflict_beyond_the_eighth_parameter_is_reported() {
    let mut letters = vec![Letter::Harness; 10];
    letters.push(Letter::HarnessMut);

    match verify(&letters) {
        Ok(()) => {}
        Err(report) => panic!("{report}"),
    }
}

#[test]
fn a_conflict_separated_by_ordinary_parameters_is_reported() {
    let letters = [
        Letter::Harness,
        Letter::Ordinary,
        Letter::Ordinary,
        Letter::Ordinary,
        Letter::HarnessMut,
    ];

    match verify(&letters) {
        Ok(()) => {}
        Err(report) => panic!("{report}"),
    }
}

/// The generated sample must keep reaching the two shapes that make the
/// property meaningful, so a narrowed strategy cannot pass vacuously.
///
/// A uniform draw over the twelve letters reaches a conflict at parameter 8 or
/// later in only about 2.5% of cases, below the plan's 5% floor. The sample
/// therefore mixes the uniform arm with two arms that construct the shapes
/// directly. Every sampled signature is classified here as well as by the
/// property above, so the tally measures exactly the shapes the property
/// checks.
///
/// The runner is seeded deterministically: this test measures the generator
/// itself, and a seed from the environment would let a lucky draw hide a
/// generator that has stopped producing far or separated conflicts.
#[test]
fn generated_signatures_reach_far_and_separated_conflicts() {
    let mut runner = TestRunner::new_with_rng(
        Config {
            cases: 256,
            ..Config::default()
        },
        TestRng::deterministic_rng(RngAlgorithm::ChaCha),
    );
    let sampled = Cell::new(0usize);
    let far = Cell::new(0usize);
    let separated = Cell::new(0usize);

    let outcome = runner.run(&signature_strategy(), |letters| {
        if !is_rendered(&letters) {
            return Ok(());
        }
        if let Err(report) = verify(&letters) {
            return Err(proptest::test_runner::TestCaseError::fail(report));
        }
        sampled.set(sampled.get() + 1);
        let modes: Vec<Option<super::HarnessAccess>> =
            letters.iter().map(|letter| letter.mode()).collect();
        if let Some(conflict) = oracle(&modes) {
            if conflict.request >= 8 {
                far.set(far.get() + 1);
            }
            // Three parameters with no harness request strictly between the
            // first request and the conflicting one.
            let between = letters
                .get(conflict.earlier + 1..conflict.request)
                .unwrap_or_default();
            if between.len() >= 3 && between.iter().all(|letter| letter.mode().is_none()) {
                separated.set(separated.get() + 1);
            }
        }
        Ok(())
    });

    assert!(
        outcome.is_ok(),
        "the sampling run should not abandon a case: {outcome:?}"
    );
    assert!(
        sampled.get() > 0,
        "the sample should contain rendered signatures"
    );
    assert!(
        far.get() * 20 >= sampled.get(),
        concat!(
            "at least 5% of sampled signatures should conflict at parameter 8 or later: ",
            "{}/{}, sample",
        ),
        far.get(),
        sampled.get()
    );
    assert!(
        separated.get() * 20 >= sampled.get(),
        concat!(
            "at least 5% should separate the conflicting requests by three ordinary ",
            "parameters: {}/{}, sample",
        ),
        separated.get(),
        sampled.get()
    );
}

#[test]
fn long_compatible_signatures_are_accepted() {
    let letters = vec![Letter::Harness; 16];

    match verify(&letters) {
        Ok(()) => {}
        Err(report) => panic!("{report}"),
    }
}
