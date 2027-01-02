//! Tests for missing, single, and ambiguous step-definition validation outcomes.
//! Add per-function `#[expect(...)]` entries rather than file-wide lint suppressions.
use rstest::rstest;
use serial_test::serial;

use super::{crate_id::normalize_crate_id, *};

mod cases;
mod identities;
mod raw_exact;
mod registry_hints;
mod shared_corpus;
mod support;
use self::{
    cases::{AmbiguousCase, PatternCase, RegistrationCase, ScopedCase, StrictCase},
    support::{assert_bullet_count, clear_registry, create_test_step},
};

#[rstest]
#[case::basic(PatternCase { pattern: "a step", text: "a step" })]
#[case::placeholder(PatternCase {
    pattern: "I have {item}",
    text: "I have apples",
})]
#[case::typed(PatternCase {
    pattern: "number {n:u32}",
    text: "number 42",
})]
#[serial]
fn validates_step_patterns(#[case] case: PatternCase<'_>) {
    clear_registry();
    register_step(
        StepKeyword::Given,
        &syn::LitStr::new(case.pattern, proc_macro2::Span::call_site()),
    );
    let steps = [create_test_step(StepKeyword::Given, case.text)];
    assert!(validate_steps_exist(&steps, true).is_ok());
    assert!(validate_steps_exist(&steps, false).is_ok());
}

#[rstest]
#[case::missing_step(StrictCase {
    foreign: None,
    text: "missing",
})]
#[case::foreign_crate_step(StrictCase {
    foreign: Some(("a step", "other")),
    text: "a step",
})]
#[serial]
fn validates_strict_mode_errors(#[case] case: StrictCase<'_>) {
    clear_registry();
    if let Some((pattern, crate_id)) = case.foreign {
        register_step_for_crate(StepKeyword::Given, pattern, crate_id);
    }
    let steps = [create_test_step(StepKeyword::Given, case.text)];
    assert!(validate_steps_exist(&steps, true).is_err());
    assert!(validate_steps_exist(&steps, false).is_ok());
}

#[rstest]
#[case::literal(AmbiguousCase {
    pattern_a: "a step",
    pattern_b: "a step",
    text: "a step",
})]
#[case::equal_specificity(AmbiguousCase {
    pattern_a: "ambiguity {left} tail",
    pattern_b: "ambiguity head {right}",
    text: "ambiguity head tail",
})]
#[serial]
fn errors_when_step_ambiguous(#[case] case: AmbiguousCase<'_>) {
    clear_registry();
    let lit_a = syn::LitStr::new(case.pattern_a, proc_macro2::Span::call_site());
    let lit_b = syn::LitStr::new(case.pattern_b, proc_macro2::Span::call_site());
    register_step(StepKeyword::Given, &lit_a);
    register_step(StepKeyword::Given, &lit_b);
    let steps = [create_test_step(StepKeyword::Given, case.text)];
    let err = match validate_steps_exist(&steps, false) {
        Err(e) => e.to_string(),
        Ok(()) => panic!("expected ambiguous step error"),
    };
    assert!(err.contains("Ambiguous step definition"));
    assert!(err.contains(case.pattern_a));
    assert!(err.contains(case.pattern_b));
    assert_bullet_count(&err, 2);
    assert!(validate_steps_exist(&steps, true).is_err());
}

#[rstest]
#[case::typed_beats_generic("I have {item}", "I have {n:u32}", "I have 1")]
#[case::exact_beats_regex("I have {item}", "I have 1", "I have 1")]
#[case::more_literals_wins("overlap {item}", "overlap apples {tail}", "overlap apples today")]
#[serial]
fn validation_uses_shared_resolution_precedence(
    #[case] loser: &str,
    #[case] winner: &str,
    #[case] text: &str,
) {
    clear_registry();
    let lit_loser = syn::LitStr::new(loser, proc_macro2::Span::call_site());
    let lit_winner = syn::LitStr::new(winner, proc_macro2::Span::call_site());
    register_step(StepKeyword::Given, &lit_loser);
    register_step(StepKeyword::Given, &lit_winner);
    let steps = [create_test_step(StepKeyword::Given, text)];
    assert!(
        validate_steps_exist(&steps, true).is_ok(),
        "the uniquely ranked definition must validate in strict mode"
    );
    assert!(
        validate_steps_exist(&steps, false).is_ok(),
        "the uniquely ranked definition must validate in non-strict mode"
    );
}

#[rstest]
#[serial]
fn aborts_on_invalid_step_pattern() {
    clear_registry();
    // proc-macro-error3 panics outside macro contexts; assert expected message
    let Err(err) = std::panic::catch_unwind(|| {
        register_step(
            StepKeyword::Given,
            &syn::LitStr::new("unclosed {", proc_macro2::Span::call_site()),
        );
    }) else {
        panic!("expected invalid step pattern to abort");
    };
    let msg = err
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| err.downcast_ref::<&str>().copied());
    let Some(msg) = msg else {
        panic!("panic payload must be a string");
    };
    assert!(
        msg.contains("proc-macro-error3 API cannot be used outside of `entry_point` invocation")
    );

    assert!(rstest_bdd_patterns::build_regex_from_pattern("unclosed {").is_err());
}

#[test]
#[serial]
fn exact_definition_wins_among_three_matches() {
    clear_registry();
    let lit_a = syn::LitStr::new("I have {item}", proc_macro2::Span::call_site());
    let lit_b = syn::LitStr::new("I have {n:u32}", proc_macro2::Span::call_site());
    let lit_c = syn::LitStr::new("I have 1", proc_macro2::Span::call_site());
    register_step(StepKeyword::Given, &lit_a);
    register_step(StepKeyword::Given, &lit_b);
    register_step(StepKeyword::Given, &lit_c);
    let steps = [create_test_step(StepKeyword::Given, "I have 1")];
    assert!(
        validate_steps_exist(&steps, true).is_ok(),
        "raw exact text must win even when stricter definitions also match"
    );
    assert!(
        validate_steps_exist(&steps, false).is_ok(),
        "non-strict validation must accept the exact winner"
    );
}

#[test]
#[serial]
fn scoped_validation_uses_only_selected_libraries() {
    clear_registry();
    let account = syn::LitStr::new("the domain is empty", proc_macro2::Span::call_site());
    let filesystem = syn::LitStr::new("the domain is empty", proc_macro2::Span::call_site());
    register_step_in_library(StepKeyword::Given, &account, "accounts");
    register_step_in_library(StepKeyword::Given, &filesystem, "filesystem");
    let steps = [create_test_step(StepKeyword::Given, "the domain is empty")];
    let accounts = vec![Box::<str>::from("accounts")];

    assert!(validate_steps_exist_in_scope(&steps, &accounts, true).is_ok());

    let partly_external = vec![
        Box::<str>::from("accounts"),
        Box::<str>::from("external::shared"),
    ];
    let external_step = [create_test_step(
        StepKeyword::Given,
        "an externally defined step",
    )];
    assert!(validate_steps_exist_in_scope(&external_step, &partly_external, true).is_ok());
}

fn scoped_validation_error(case: ScopedCase<'_>) -> String {
    clear_registry();
    for (library, pattern) in case.definitions {
        let pattern = syn::LitStr::new(pattern, proc_macro2::Span::call_site());
        register_step_in_library(StepKeyword::Given, &pattern, library);
    }
    let steps = [create_test_step(StepKeyword::Given, "the domain is empty")];
    let libraries = case
        .selected
        .iter()
        .map(|library| Box::<str>::from(*library))
        .collect::<Vec<_>>();

    let Err(error) = validate_steps_exist_in_scope(&steps, &libraries, true) else {
        return String::from("scoped validation fixture unexpectedly succeeded");
    };
    error.to_string()
}

#[test]
#[serial]
fn scoped_validation_reports_unselected_library_hints() {
    let error = scoped_validation_error(ScopedCase {
        definitions: &[
            ("accounts", "a different account step"),
            ("filesystem", "the domain is empty"),
        ],
        selected: &["accounts"],
    });
    assert!(error.contains("Selected libraries: [accounts]"));
    assert!(error.contains("unselected libraries"));
    assert!(error.contains("filesystem"));
}

#[test]
#[serial]
fn scoped_validation_reports_equal_candidates_without_precedence() {
    let error = scoped_validation_error(ScopedCase {
        definitions: &[
            ("filesystem", "the domain is empty"),
            ("accounts", "the domain is empty"),
        ],
        selected: &["filesystem", "accounts"],
    });
    assert!(
        error.contains("Ambiguous step definition"),
        "error must report the ambiguity: {error}"
    );
    assert!(
        error.contains("Selected libraries: [filesystem, accounts]"),
        "error must report the selected libraries in input order: {error}"
    );
    assert!(
        error.contains("  - accounts: 'the domain is empty' (line 1, column 0)\n")
            && error.ends_with("  - filesystem: 'the domain is empty' (line 1, column 0)"),
        "tied candidates must render canonical entries with call-site locations: {error}"
    );
    let (Some(accounts_entry), Some(filesystem_entry)) = (
        error.find("\n  - accounts: 'the domain is empty'"),
        error.find("\n  - filesystem: 'the domain is empty'"),
    ) else {
        panic!("both tied candidates must be listed: {error}");
    };
    assert!(
        accounts_entry < filesystem_entry,
        "candidate entries must be ordered canonically: {error}"
    );
}

#[test]
#[serial]
fn scoped_validation_prefers_exact_then_scored_regex() -> Result<(), String> {
    clear_registry();
    let exact = syn::LitStr::new("the domain is empty", proc_macro2::Span::call_site());
    let specific = syn::LitStr::new("the domain is {what}", proc_macro2::Span::call_site());
    register_step_in_library(StepKeyword::Given, &specific, "accounts");
    register_step_in_library(StepKeyword::Given, &exact, "filesystem");
    let steps = [create_test_step(StepKeyword::Given, "the domain is empty")];
    let libraries = vec![Box::<str>::from("filesystem"), Box::<str>::from("accounts")];
    validate_steps_exist_in_scope(&steps, &libraries, true)
        .map_err(|error| format!("exact definition must beat a regex match: {error}"))?;
    let regex_text = [create_test_step(StepKeyword::Given, "the domain is busy")];
    validate_steps_exist_in_scope(&regex_text, &libraries, true)
        .map_err(|error| format!("specific regex must win when no exact exists: {error}"))
}

#[test]
#[serial]
fn scoped_validation_unknown_library_defers_strict_validation() -> Result<(), String> {
    clear_registry();
    let pattern = syn::LitStr::new("the domain is empty", proc_macro2::Span::call_site());
    register_step_in_library(StepKeyword::Given, &pattern, "accounts");
    let steps = [create_test_step(
        StepKeyword::Given,
        "a step only an external library defines",
    )];
    let libraries = vec![
        Box::<str>::from("accounts"),
        Box::<str>::from("external::shared"),
    ];
    validate_steps_exist_in_scope(&steps, &libraries, true)
        .map_err(|error| format!("unknown library must defer the whole check: {error}"))?;
    validate_steps_exist_in_scope(&steps, &libraries, false)
        .map_err(|error| format!("non-strict mode must also defer: {error}"))
}

#[test]
#[serial]
fn scoped_validation_treats_repeated_library_as_one_vocabulary() -> Result<(), String> {
    clear_registry();
    let pattern = syn::LitStr::new("the domain is empty", proc_macro2::Span::call_site());
    register_step_in_library(StepKeyword::Given, &pattern, "accounts");
    let steps = [create_test_step(StepKeyword::Given, "the domain is empty")];
    let libraries = vec![Box::<str>::from("accounts"), Box::<str>::from("accounts")];
    validate_steps_exist_in_scope(&steps, &libraries, true)
        .map_err(|error| format!("repeated library must not create a tie: {error}"))
}

#[test]
#[serial]
fn scoped_validation_applies_exact_and_specificity_precedence() -> Result<(), String> {
    clear_registry();
    let generic = syn::LitStr::new("I have {item}", proc_macro2::Span::call_site());
    let typed = syn::LitStr::new("I have {n:u32}", proc_macro2::Span::call_site());
    let exact = syn::LitStr::new("I have 1", proc_macro2::Span::call_site());
    register_step_in_library(StepKeyword::Given, &generic, "accounts");
    register_step_in_library(StepKeyword::Given, &typed, "accounts");
    register_step_in_library(StepKeyword::Given, &exact, "filesystem");
    let steps = [create_test_step(StepKeyword::Given, "I have 1")];
    let libraries = vec![Box::<str>::from("accounts"), Box::<str>::from("filesystem")];
    validate_steps_exist_in_scope(&steps, &libraries, true)
        .map_err(|error| format!("exact definition must win across selected libraries: {error}"))?;
    let typed_steps = [create_test_step(StepKeyword::Given, "I have 7")];
    validate_steps_exist_in_scope(&typed_steps, &libraries, true)
        .map_err(|error| format!("typed definition must win over generic: {error}"))
}

fn registration_index_counts(
    case: RegistrationCase<'_>,
    register: impl FnOnce(),
) -> Result<(usize, usize), String> {
    clear_registry();
    register();

    let registry = REGISTERED.lock_ignoring_poison();
    let crate_id = normalize_crate_id(case.crate_id);
    let defs = registry.get(crate_id.as_ref()).ok_or_else(|| {
        format!("registration should create a crate definition entry for {crate_id}")
    })?;
    let global_count = defs.patterns(StepKeyword::Given).len();
    let scoped_count = defs
        .scoped_by_kw
        .get(&(Box::<str>::from(case.library), StepKeyword::Given))
        .map_or(0, Vec::len);

    Ok((global_count, scoped_count))
}

#[test]
#[serial]
fn global_registration_populates_global_and_scoped_indexes() -> Result<(), String> {
    let crate_id = "global-registration-test";
    let counts = registration_index_counts(
        RegistrationCase {
            crate_id,
            library: "rstest_bdd::global",
        },
        || register_step_for_crate(StepKeyword::Given, "the global step", crate_id),
    )?;

    assert_eq!(counts, (1, 1));
    Ok(())
}

#[test]
#[serial]
fn named_library_registration_avoids_global_index() -> Result<(), String> {
    let crate_id = current_crate_id();
    let pattern = syn::LitStr::new("the named step", proc_macro2::Span::call_site());
    let counts = registration_index_counts(
        RegistrationCase {
            crate_id,
            library: "accounts",
        },
        || register_step_in_library(StepKeyword::Given, &pattern, "accounts"),
    )?;

    assert_eq!(counts, (0, 1));
    Ok(())
}
