//! Exhaustive end-to-end check of the compile-time decision (E2).
//!
//! Every signature of length zero to three over the twelve-letter alphabet is
//! rendered as real tokens, classified, and compared with the real-`RefCell`
//! oracle. When the oracle conflicts, the diagnostic must be spanned at the
//! oracle's request parameter and name both it and the first harness request.

use std::collections::HashSet;

use super::{
    HarnessAccess,
    oracle::oracle,
    signature_model::{LETTERS, Letter, is_rendered},
};

/// All letter sequences of length zero to three.
fn signatures() -> Vec<Vec<Letter>> {
    let mut all = vec![Vec::new()];
    let mut frontier = vec![Vec::new()];
    for _ in 0..3 {
        let mut next = Vec::new();
        for prefix in &frontier {
            for letter in LETTERS {
                let mut candidate = prefix.clone();
                candidate.push(letter);
                next.push(candidate);
            }
        }
        all.extend(next.iter().cloned());
        frontier = next;
    }
    all
}

#[test]
fn the_alphabet_enumeration_is_complete() {
    let all = signatures();

    assert_eq!(
        all.len(),
        1885,
        "lengths zero to three over twelve letters are 1 + 12 + 144 + 1728"
    );
}

/// The verdict and count class of one generated signature.
fn verify_one(letters: &[Letter]) -> (bool, usize, usize) {
    let modes: Vec<Option<HarnessAccess>> = letters.iter().map(|letter| letter.mode()).collect();
    let conflict = oracle(&modes).is_some();
    let exclusive = modes
        .iter()
        .filter(|mode| matches!(mode, Some(HarnessAccess::Exclusive)))
        .count();
    let shared = modes
        .iter()
        .filter(|mode| matches!(mode, Some(HarnessAccess::Shared)))
        .count();
    (conflict, exclusive.min(2), shared.min(1))
}

#[test]
fn classifier_matches_the_refcell_oracle_up_to_length_three() {
    for letters in signatures() {
        if !is_rendered(&letters) {
            continue;
        }
        match super::signature_model::verify(&letters) {
            Ok(()) => {}
            Err(report) => panic!("{report}"),
        }
    }
}

#[test]
fn the_alphabet_enumeration_reaches_every_class() {
    let mut classes = HashSet::new();
    let mut conflicts = 0usize;
    let mut accepted = 0usize;
    for letters in signatures() {
        if !is_rendered(&letters) {
            continue;
        }
        let (conflict, exclusive, shared) = verify_one(&letters);
        if conflict {
            conflicts += 1;
        } else {
            accepted += 1;
        }
        classes.insert((exclusive, shared));
    }

    assert!(conflicts > 0, "the enumeration must reach conflicting rows");
    assert!(accepted > 0, "the enumeration must reach compatible rows");
    for class in [(0, 0), (0, 1), (1, 0), (1, 1), (2, 0), (2, 1)] {
        assert!(
            classes.contains(&class),
            "the enumeration should reach the class {class:?}"
        );
    }
}
