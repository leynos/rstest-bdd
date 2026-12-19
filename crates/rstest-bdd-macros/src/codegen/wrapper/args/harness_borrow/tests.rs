//! Access-mode projection, real-`RefCell` differential, signature-level
//! conformance, and property tests.
//!
//! The projection table pins which spellings contribute a harness borrow. The
//! exhaustive differential compares the kernel with the real `RefCell`
//! behaviour it models, including the reported witness positions; the
//! rendered-signature table extends the comparison through the full classifier
//! pipeline; and the property test extends that comparison to long generated
//! sequences.

use std::collections::HashSet;

use proptest::prelude::*;
use rstest::rstest;
use syn::parse_quote;

use super::{
    super::{Arg, ExtractedArgs, extract_args},
    HarnessAccess,
    access_requests,
    kernel,
    signature_model::{LETTERS, Letter, is_rendered, oracle, verify},
};

/// Classify a step source and project its harness access modes.
fn modes(source: &str) -> Vec<Option<HarnessAccess>> {
    let mut func: syn::ItemFn = match syn::parse_str(source) {
        Ok(func) => func,
        Err(err) => panic!("test source should parse as a function: {err}"),
    };
    let mut placeholders = std::collections::HashSet::new();
    let args: ExtractedArgs = match extract_args(&mut func, &mut placeholders) {
        Ok(args) => args,
        Err(err) => panic!("classification should succeed for {source}: {err}"),
    };
    access_requests(&args.args)
}

#[rstest]
#[case::shared_elided("fn s(cx: Harness<Ctx>) {}", &[Some(HarnessAccess::Shared)][..])]
#[case::shared_elided_lifetime("fn s(cx: Harness<'_, Ctx>) {}", &[Some(HarnessAccess::Shared)][..])]
#[case::shared_named_lifetime(
    "fn s<'a>(cx: Harness<'a, Ctx>) {}",
    &[Some(HarnessAccess::Shared)][..]
)]
#[case::exclusive_extractor("fn s(cx: HarnessMut<Ctx>) {}", &[Some(HarnessAccess::Exclusive)][..])]
#[case::marker_shared("fn s(#[harness_context] cx: &Ctx) {}", &[Some(HarnessAccess::Shared)][..])]
#[case::marker_exclusive(
    "fn s(#[harness_context] cx: &mut Ctx) {}",
    &[Some(HarnessAccess::Exclusive)][..]
)]
#[case::marker_owned("fn s(#[harness_context] cx: Ctx) {}", &[Some(HarnessAccess::Shared)][..])]
#[case::legacy_shared(
    "fn s(#[from(rstest_bdd_harness_context)] cx: &Ctx) {}",
    &[Some(HarnessAccess::Shared)][..]
)]
#[case::legacy_exclusive(
    "fn s(#[from(rstest_bdd_harness_context)] cx: &mut Ctx) {}",
    &[Some(HarnessAccess::Exclusive)][..]
)]
#[case::legacy_owned(
    "fn s(#[from(rstest_bdd_harness_context)] cx: Ctx) {}",
    &[Some(HarnessAccess::Shared)][..]
)]
#[case::parameter_named(
    "fn s(rstest_bdd_harness_context: &mut Ctx) {}",
    &[Some(HarnessAccess::Exclusive)][..]
)]
#[case::opt_out("fn s(#[from(other)] other: Harness<Ctx>) {}", &[None][..])]
#[case::ordinary_reference("fn s(world: &World) {}", &[None][..])]
#[case::owned_fixture("fn s(world: World) {}", &[None][..])]
#[case::datatable("fn s(datatable: Vec<Vec<String>>) {}", &[None][..])]
#[case::docstring("fn s(docstring: String) {}", &[None][..])]
#[case::mixed(
    "fn s(first: Harness<Ctx>, world: &mut World) {}",
    &[Some(HarnessAccess::Shared), None][..]
)]
fn projection_maps_each_spelling(#[case] source: &str, #[case] expected: &[Option<HarnessAccess>]) {
    assert_eq!(
        modes(source),
        expected,
        "the projection for {source} should match its access modes"
    );
}

/// A `#[step_args]` struct projects to `None`.
///
/// The row lives outside the projection table because the step-struct
/// classifier requires a non-empty placeholder set. The struct claims and
/// clears the placeholder, so the source needs no other parameter (a second
/// parameter binding it would be rejected as a blocked placeholder).
#[test]
fn step_struct_projects_to_none() {
    let mut func: syn::ItemFn = parse_quote!(
        fn s(#[step_args] args: Args) {}
    );
    let mut placeholders = std::collections::HashSet::from(["value".to_owned()]);
    let args: ExtractedArgs = match extract_args(&mut func, &mut placeholders) {
        Ok(args) => args,
        Err(err) => panic!("a step-args struct with a placeholder should classify: {err}"),
    };

    assert_eq!(
        access_requests(&args.args),
        vec![None],
        "a step-args struct never requests the harness context"
    );
}

/// Step-argument parameters project to `None` like any other non-harness one.
#[test]
fn step_arguments_project_to_none() {
    let source = "fn s(count: u32) {}";
    let mut func: syn::ItemFn = match syn::parse_str(source) {
        Ok(func) => func,
        Err(err) => panic!("test source should parse as a function: {err}"),
    };
    let mut placeholders = std::collections::HashSet::from(["count".to_owned()]);
    let args: ExtractedArgs = match extract_args(&mut func, &mut placeholders) {
        Ok(args) => args,
        Err(err) => panic!("a step argument should classify: {err}"),
    };

    assert!(
        matches!(args.args.as_slice(), [Arg::Step { .. }]),
        "the parameter is a step argument"
    );
    assert_eq!(
        access_requests(&args.args),
        vec![None],
        "step arguments never request the harness context"
    );
}

/// Every sequence of the three request values up to `max_len`.
fn sequences(max_len: usize) -> Vec<Vec<Option<HarnessAccess>>> {
    let alphabet = [
        None,
        Some(HarnessAccess::Shared),
        Some(HarnessAccess::Exclusive),
    ];
    let mut all = vec![Vec::new()];
    let mut frontier = vec![Vec::new()];
    for _ in 0..max_len {
        let mut next = Vec::new();
        for prefix in &frontier {
            for item in alphabet {
                let mut candidate = prefix.clone();
                candidate.push(item);
                next.push(candidate);
            }
        }
        all.extend(next.iter().cloned());
        frontier = next;
    }
    all
}

/// Count exclusive and shared requests in one sequence.
fn counts(requests: &[Option<HarnessAccess>]) -> (usize, usize) {
    let exclusive = requests
        .iter()
        .filter(|request| matches!(request, Some(HarnessAccess::Exclusive)))
        .count();
    let shared = requests
        .iter()
        .filter(|request| matches!(request, Some(HarnessAccess::Shared)))
        .count();
    (exclusive, shared)
}

#[test]
fn classifier_agrees_with_real_refcell_up_to_length_seven() {
    let sequences = sequences(7);
    assert_eq!(
        sequences.len(),
        (3usize.pow(8) - 1).div_ceil(2),
        "the enumeration should contain every sequence up to length seven"
    );

    let mut classes = std::collections::HashSet::new();
    let mut conflicts = 0usize;
    let mut accepted = 0usize;
    for requests in &sequences {
        let ours = kernel::first_harness_conflict(requests);
        let real = oracle(requests);
        assert_eq!(
            ours, real,
            "the kernel and the RefCell oracle must agree on {requests:?}"
        );
        let (exclusive, shared) = counts(requests);
        classes.insert((exclusive.min(2), shared.min(1)));
        if ours.is_some() {
            conflicts += 1;
        } else {
            accepted += 1;
        }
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
        match verify(&letters) {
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

proptest! {
    #[test]
    fn kernel_matches_real_refcell_on_generated_sequences(
        requests in proptest::collection::vec(
            proptest::option::of(proptest::sample::select(vec![
                HarnessAccess::Shared,
                HarnessAccess::Exclusive,
            ])),
            0..=256,
        )
    ) {
        prop_assert_eq!(
            kernel::first_harness_conflict(&requests),
            oracle(&requests),
            "the kernel and the RefCell oracle must agree",
        );
    }
}
