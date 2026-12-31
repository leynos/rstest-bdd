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
};
use rstest_bdd_macros::{given, step_library};

const TIE_STEP: &str = "scoped parity tie";
const EXACT_STEP: &str = "scoped parity exact";
const TYPED_STEP: &str = "scoped parity 7 value";
const MISSING_STEP: &str = "scoped parity missing";

static ACCOUNTS_TIE_CALLED: AtomicUsize = AtomicUsize::new(0);
static FILESYSTEM_TIE_CALLED: AtomicUsize = AtomicUsize::new(0);
static ACCOUNTS_EXACT_CALLED: AtomicUsize = AtomicUsize::new(0);
static TYPED_CALLED: AtomicUsize = AtomicUsize::new(0);

#[given("scoped parity {item}")]
fn global_generic(_item: String) {}

#[step_library]
mod scoped_parity_filesystem {
    //! Filesystem vocabulary registered first, so later definitions are added
    //! after it within the selected scope's iteration order.

    use super::{Ordering, TYPED_CALLED, given};

    #[given("scoped parity tie")]
    fn filesystem_tie() { super::FILESYSTEM_TIE_CALLED.fetch_add(1, Ordering::SeqCst); }

    #[given("scoped parity {n:u32} value")]
    fn filesystem_typed(_n: u32) { TYPED_CALLED.fetch_add(1, Ordering::SeqCst); }
}

#[step_library]
mod scoped_parity_accounts {
    //! Account vocabulary registered after the filesystem vocabulary.

    use super::{Ordering, given};

    #[given("scoped parity tie")]
    fn accounts_tie() { super::ACCOUNTS_TIE_CALLED.fetch_add(1, Ordering::SeqCst); }

    #[given("scoped parity exact")]
    fn accounts_exact() { super::ACCOUNTS_EXACT_CALLED.fetch_add(1, Ordering::SeqCst); }
}

const FILESYSTEM: StepLibraryId =
    StepLibraryId::new(concat!(module_path!(), "::scoped_parity_filesystem"));
const ACCOUNTS: StepLibraryId =
    StepLibraryId::new(concat!(module_path!(), "::scoped_parity_accounts"));
const UNKNOWN: StepLibraryId = StepLibraryId::new("unknown_library");

fn reset_counters() {
    for counter in [
        &ACCOUNTS_TIE_CALLED,
        &FILESYSTEM_TIE_CALLED,
        &ACCOUNTS_EXACT_CALLED,
        &TYPED_CALLED,
    ] {
        counter.store(0, Ordering::SeqCst);
    }
}

fn look(
    scope: StepScope,
    keyword: StepKeyword,
    text: &str,
) -> Result<Option<&'static rstest_bdd::Step>, rstest_bdd::StepLookupError> {
    find_step_with_metadata_in_scope(scope, keyword, StepText::from(text))
}

#[test]
fn overlapping_literal_and_typed_definitions_resolve_by_score() {
    reset_counters();
    let scope = StepScope::new(&[FILESYSTEM, ACCOUNTS]);
    let typed = look(scope, StepKeyword::Given, TYPED_STEP)
        .expect("typed lookup is unambiguous")
        .expect("typed definition exists");
    assert_eq!(
        typed.pattern.as_str(),
        "scoped parity {n:u32} value",
        "scoped typed pattern must win the specific lookup"
    );
    assert!(
        TYPED_CALLED.load(Ordering::SeqCst) == 0,
        "pure lookups never execute"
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
        over_generic.pattern.as_str() != typed.pattern.as_str(),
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
}

#[test]
fn reversed_registration_and_scope_order_do_not_change_the_winner() {
    let forward = StepScope::new(&[FILESYSTEM, ACCOUNTS]);
    let reversed = StepScope::new(&[ACCOUNTS, FILESYSTEM]);
    for text in [TYPED_STEP, EXACT_STEP] {
        let first = look(forward, StepKeyword::Given, text).expect("unambiguous");
        let second = look(reversed, StepKeyword::Given, text).expect("unambiguous");
        assert_eq!(
            first.map(|step| (step.module_path, step.pattern.as_str())),
            second.map(|step| (step.module_path, step.pattern.as_str())),
            "scope order must not decide the winner for {text:?}"
        );
    }
}

#[test]
fn repeated_library_reference_is_idempotent_for_unique_and_tied_lookups() {
    let single_scope = StepScope::new(&[FILESYSTEM, ACCOUNTS]);
    let repeated_scope = StepScope::new(&[FILESYSTEM, FILESYSTEM, ACCOUNTS, FILESYSTEM]);

    let single = look(single_scope, StepKeyword::Given, EXACT_STEP).expect("unambiguous");
    let repeated = look(repeated_scope, StepKeyword::Given, EXACT_STEP).expect("unambiguous");
    assert_eq!(
        single.map(|step| step.pattern.as_str()),
        repeated.map(|step| step.pattern.as_str()),
        "repeating a library must not change the winning pattern"
    );
    assert_eq!(
        single.map(|step| step.module_path),
        repeated.map(|step| step.module_path),
        "repeating a library must not change the winning module"
    );

    let tied_single = look(single_scope, StepKeyword::Given, TIE_STEP).expect_err("tied");
    let tied_repeated = look(repeated_scope, StepKeyword::Given, TIE_STEP).expect_err("tied");
    assert_eq!(
        tied_single.candidates.len(),
        2,
        "two distinct libraries tie once"
    );
    assert_eq!(
        tied_single
            .candidates
            .iter()
            .map(|step| (step.module_path, step.pattern.as_str()))
            .collect::<Vec<_>>(),
        tied_repeated
            .candidates
            .iter()
            .map(|step| (step.module_path, step.pattern.as_str()))
            .collect::<Vec<_>>(),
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
    let step = look(scope, StepKeyword::Given, EXACT_STEP)
        .expect("literal lookup is unambiguous")
        .expect("literal definitions exist");
    assert_eq!(
        step.pattern.as_str(),
        EXACT_STEP,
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
}
