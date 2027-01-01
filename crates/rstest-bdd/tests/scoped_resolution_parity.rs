//! End-to-end runtime resolution across scoped libraries.
//!
//! The fixture registers overlapping literal, typed and generic definitions in
//! two named libraries plus the global library, with registration and scope
//! orders deliberately reversed, repeated library references, and a
//! same-spelling tie. Lookups and execution go through the production scoped
//! registry API so the selection rule is exercised where users meet it.

use std::sync::atomic::{AtomicUsize, Ordering};

use rstest_bdd::{
    GLOBAL_STEP_LIBRARY,
    StepContext,
    StepKeyword,
    StepLibraryId,
    StepScope,
    StepText,
    execution::{StepExecutionRequest, execute_step},
    find_step_with_metadata_in_scope,
    unused_steps,
};
use rstest_bdd_macros::{given, step_library};

const TIE_STEP: &str = "scoped parity tie";
const EXACT_STEP: &str = "scoped parity exact";
const TYPED_STEP: &str = "scoped parity 7 value";
const OVERLAPPING_STEP: &str = "scoped overlap apples today";
const MISSING_STEP: &str = "no scoped definition matches this";

static ACCOUNTS_EXACT_CALLED: AtomicUsize = AtomicUsize::new(0);

#[given("scoped parity {item}")]
fn global_generic(_item: String) {}

#[step_library]
mod scoped_parity_filesystem {
    //! Filesystem vocabulary registered first, so later definitions are added
    //! after it within the selected scope's iteration order.

    use super::given;

    #[given("scoped parity tie")]
    fn filesystem_tie() {}

    #[given("scoped parity {n:u32} value")]
    fn filesystem_typed(_n: u32) {}

    #[given("scoped overlap {item}")]
    fn filesystem_overlap_generic(_item: String) {}

    #[given("scoped overlap apples {tail}")]
    fn filesystem_overlap_literal(_tail: String) {}
}

#[step_library]
mod scoped_parity_accounts {
    //! Account vocabulary registered after the filesystem vocabulary.

    use super::{Ordering, given};

    #[given("scoped parity tie")]
    fn accounts_tie() {}

    #[given("scoped parity exact")]
    fn accounts_exact() { super::ACCOUNTS_EXACT_CALLED.fetch_add(1, Ordering::SeqCst); }

    #[given("scoped parity {item}")]
    fn accounts_generic(_item: String) {}

    #[given("scoped overlap {item}")]
    fn accounts_overlap_generic(_item: String) {}
}

const FILESYSTEM: StepLibraryId =
    StepLibraryId::new(concat!(module_path!(), "::scoped_parity_filesystem"));
const ACCOUNTS: StepLibraryId =
    StepLibraryId::new(concat!(module_path!(), "::scoped_parity_accounts"));
const UNKNOWN: StepLibraryId = StepLibraryId::new("unknown_library");

fn reset_counters() { ACCOUNTS_EXACT_CALLED.store(0, Ordering::SeqCst); }

fn look(
    scope: StepScope,
    keyword: StepKeyword,
    text: &str,
) -> Result<Option<&'static rstest_bdd::Step>, rstest_bdd::StepLookupError> {
    find_step_with_metadata_in_scope(scope, keyword, StepText::from(text))
}

fn look_winner(scope: StepScope, text: &str) -> (&'static str, &'static str) {
    match look(scope, StepKeyword::Given, text) {
        Ok(Some(step)) => (step.module_path, step.pattern.as_str()),
        Ok(None) => panic!("lookup for {text:?} must find a definition"),
        Err(error) => panic!("lookup for {text:?} must be unambiguous: {error}"),
    }
}

#[test]
fn overlapping_literal_and_typed_definitions_resolve_by_score() {
    let scope = StepScope::new(&[FILESYSTEM, ACCOUNTS]);
    assert_eq!(
        look_winner(scope, TYPED_STEP),
        (
            concat!(module_path!(), "::scoped_parity_filesystem"),
            "scoped parity {n:u32} value"
        ),
        "the typed definition must beat the generic definition in the same scope"
    );

    let over_generic = look(
        StepScope::new(&[GLOBAL_STEP_LIBRARY]),
        StepKeyword::Given,
        "scoped parity 7",
    )
    .expect("generic lookup is unambiguous")
    .expect("generic definition exists");
    assert_eq!(
        over_generic.pattern.as_str(),
        "scoped parity {item}",
        "global generic pattern must resolve in the global library"
    );
    assert!(
        over_generic.pattern.as_str() != "scoped parity {n:u32} value",
        "the global and scoped winners must be distinct definitions"
    );

    let literal = look(scope, StepKeyword::Given, EXACT_STEP)
        .expect("literal lookup is unambiguous")
        .expect("literal definitions exist");
    assert_eq!(
        literal.pattern.as_str(),
        EXACT_STEP,
        "raw exact literal must win the exact-phrase lookup"
    );
    assert!(
        literal.module_path.ends_with("::scoped_parity_accounts"),
        "the unique account literal wins over the generic pattern"
    );
    assert_eq!(
        look_winner(scope, OVERLAPPING_STEP),
        (
            concat!(module_path!(), "::scoped_parity_filesystem"),
            "scoped overlap apples {tail}"
        ),
        "the pattern with more literal characters must beat the generic pattern"
    );
}

#[test]
fn reversed_registration_and_scope_order_do_not_change_the_winner() {
    let forward = StepScope::new(&[FILESYSTEM, ACCOUNTS]);
    let reversed = StepScope::new(&[ACCOUNTS, FILESYSTEM]);
    for text in [TYPED_STEP, EXACT_STEP, OVERLAPPING_STEP] {
        assert_eq!(
            look_winner(forward, text),
            look_winner(reversed, text),
            "scope order must not decide the winner for {text:?}"
        );
    }
}

#[test]
fn repeated_library_reference_is_idempotent_for_unique_and_tied_lookups() {
    let single_scope = StepScope::new(&[FILESYSTEM, ACCOUNTS]);
    let repeated_scope = StepScope::new(&[FILESYSTEM, FILESYSTEM, ACCOUNTS, FILESYSTEM]);

    for text in [EXACT_STEP, OVERLAPPING_STEP] {
        assert_eq!(
            look_winner(single_scope, text),
            look_winner(repeated_scope, text),
            "repeating a library must not change the winner for {text:?}"
        );
    }

    let tied_single = look(single_scope, StepKeyword::Given, TIE_STEP).expect_err("tied");
    let tied_repeated = look(repeated_scope, StepKeyword::Given, TIE_STEP).expect_err("tied");
    assert_eq!(
        tied_single.candidates.len(),
        2,
        "two distinct libraries tie once"
    );
    let identities = |error: &rstest_bdd::StepLookupError| {
        error
            .candidates
            .iter()
            .map(|step| (step.module_path, step.pattern.as_str()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        identities(&tied_single),
        identities(&tied_repeated),
        "repeating a library must not multiply or reorder tied identities"
    );
}

#[test]
fn tie_diagnostics_list_every_candidate_canonically() {
    let first = look(
        StepScope::new(&[FILESYSTEM, ACCOUNTS]),
        StepKeyword::Given,
        TIE_STEP,
    )
    .expect_err("the same spelling in two libraries ties");
    let second = look(
        StepScope::new(&[ACCOUNTS, FILESYSTEM]),
        StepKeyword::Given,
        TIE_STEP,
    )
    .expect_err("the same spelling in two libraries ties");
    assert_eq!(
        first.candidates.len(),
        2,
        "the tie must retain both candidate definitions"
    );
    let candidates_of = |error: &rstest_bdd::StepLookupError| {
        error
            .candidates
            .iter()
            .map(|step| (step.module_path, step.pattern.as_str()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        candidates_of(&first),
        candidates_of(&second),
        "tied candidate order must not depend on scope order"
    );
    let libraries: Vec<_> = first
        .candidates
        .iter()
        .map(|step| step.module_path)
        .collect();
    let mut sorted_libraries = libraries.clone();
    sorted_libraries.sort_unstable();
    assert!(
        libraries == sorted_libraries,
        "tied diagnostics are sorted by module path: {libraries:?}"
    );
    assert!(
        first
            .to_string()
            .contains("scoped_parity_accounts 'scoped parity tie'")
            && first
                .to_string()
                .contains("scoped_parity_filesystem 'scoped parity tie'"),
        "diagnostic must name every tied library: {first}"
    );
}

#[test]
fn miss_and_wrong_keyword_are_absences_not_errors() {
    let scope = StepScope::new(&[FILESYSTEM, ACCOUNTS]);
    assert!(
        look(scope, StepKeyword::Given, MISSING_STEP)
            .expect("unmatched lookup is not an error")
            .is_none(),
        "missing phrase must resolve to absence"
    );
    assert!(
        look(scope, StepKeyword::When, EXACT_STEP)
            .expect("wrong keyword is not an error")
            .is_none(),
        "phase mismatch must resolve to absence"
    );
    assert!(
        look(StepScope::new(&[UNKNOWN]), StepKeyword::Given, EXACT_STEP)
            .expect("absent library is not an error")
            .is_none(),
        "a selected library with no definitions contributes nothing"
    );
    assert!(
        look(scope, StepKeyword::Given, EXACT_STEP)
            .expect("literal exists")
            .is_some(),
        "precondition: the phrase exists in the selected scope"
    );
}

#[test]
fn executing_a_scoped_step_marks_only_the_winning_definition_used() {
    reset_counters();
    let scope = StepScope::new(&[FILESYSTEM, ACCOUNTS]);
    assert_eq!(
        look_winner(scope, EXACT_STEP),
        (
            concat!(module_path!(), "::scoped_parity_accounts"),
            EXACT_STEP
        ),
        "execution fixture must select the exact literal definition"
    );
    let request = StepExecutionRequest {
        scope,
        index: 0,
        keyword: StepKeyword::Given,
        text: EXACT_STEP,
        docstring: None,
        table: None,
        feature_path: "scoped_resolution_parity.feature",
        scenario_name: "execution",
    };
    execute_step(&request, &mut StepContext::default()).expect("exact step executes");
    let accounts = ACCOUNTS_EXACT_CALLED.load(Ordering::SeqCst);
    assert!(
        accounts == 1,
        "execution must run the unique account winner: {accounts}"
    );
    let winner = look(scope, StepKeyword::Given, EXACT_STEP)
        .expect("literal lookup is unambiguous")
        .expect("literal definitions exist");
    let typed_loser = look(scope, StepKeyword::Given, TYPED_STEP)
        .expect("typed lookup is unambiguous")
        .expect("typed definition exists");
    let generic_loser = look(
        StepScope::new(&[ACCOUNTS]),
        StepKeyword::Given,
        "scoped parity 7",
    )
    .expect("account generic lookup is unambiguous")
    .expect("account generic definition exists");
    let tie_err = look(scope, StepKeyword::Given, TIE_STEP).expect_err("tie");
    assert_eq!(
        tie_err.candidates.len(),
        2,
        "the tie fixture must expose both tied definitions"
    );
    let Some(first_tie) = tie_err.candidates.first() else {
        panic!("the tie fixture must expose both tied definitions");
    };
    let unused: Vec<_> = unused_steps()
        .into_iter()
        .map(|step| (step.module_path, step.pattern.as_str()))
        .collect();
    assert!(
        !unused.contains(&(winner.module_path, winner.pattern.as_str())),
        "the executed winner must be marked used: {unused:?}"
    );
    for loser in [
        (typed_loser.module_path, typed_loser.pattern.as_str()),
        (generic_loser.module_path, generic_loser.pattern.as_str()),
        (first_tie.module_path, first_tie.pattern.as_str()),
    ] {
        assert!(
            unused.contains(&loser),
            "the losing definition {loser:?} must stay unused: {unused:?}"
        );
    }
}
