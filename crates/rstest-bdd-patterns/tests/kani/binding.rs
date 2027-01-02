//! Bounded Kani harness for the shared binding-facts and spelling policy.
//!
//! The pure functions in `rstest_bdd_patterns::step_pattern` and the binding
//! derivation in `rstest_bdd_patterns::binding` decide the properties both the
//! macro and the language server rely on:
//!
//! - an explicit empty literal stays explicit, while a missing or whitespace-only literal infers
//!   from the identifier;
//! - comparing a parameter name with a placeholder removes at most one leading underscore from the
//!   parameter side, while explicit `#[from(name)]` spellings and placeholder names are never
//!   rewritten; and
//! - an excluded parameter role never consumes a placeholder, even when its name matches the
//!   placeholder exactly.
//!
//! The proof root is a standalone Kani crate, so it includes the production
//! `step_pattern.rs`, `binding/facts.rs`, `binding/pattern.rs` and
//! `binding/derive.rs` files with `#[path]`. A minimal stand-in for the shared `CompiledPattern` supplies
//! the fixed projection `PatternBinding::from_compiled` reads, so the
//! production derivation and spelling policy run without compiling the regex
//! engine. The compiled projection's own order and multiplicity properties are
//! proved in `verus/step_pattern/`.
//!
//! Kani cannot construct a symbolic `String`, so parameter names are drawn from
//! a fixed table of short valid identifiers covering zero to three leading
//! underscores, and explicit literals from a fixed table covering absent,
//! empty, blank and non-blank text. Unbounded spellings are covered by the
//! `proptest` suites in `step_pattern.rs` and `binding/tests.rs`.
//!
//! Run one harness at a time from the repository root, for example:
//!
//! ```text
//! kani crates/rstest-bdd-patterns/tests/kani/binding.rs \
//!   --harness excluded_role_cannot_consume_a_placeholder
//! ```

#[path = "../../src/step_pattern.rs"]
#[expect(dead_code, reason = "the harness exercises a subset of the shared policy")]
mod step_pattern;

#[path = "../../src/binding/facts.rs"]
#[expect(dead_code, reason = "the harness exercises a subset of the shared facts")]
mod facts;

#[path = "../../src/binding/pattern.rs"]
#[expect(dead_code, reason = "the harness exercises a subset of the shared pattern view")]
mod pattern;

#[path = "../../src/binding/derive.rs"]
#[expect(dead_code, reason = "the harness exercises a subset of the shared derivation")]
mod derive;

/// Minimal stand-in for the crate's pattern error type.
#[derive(Debug)]
pub enum PatternError {
    /// Placeholder in a pattern failed validation; the detail is unused here.
    Invalid,
}

/// Minimal stand-in for the shared compiled projection whose ordered
/// occurrences and distinct names `PatternBinding::from_compiled` reads.
#[derive(Debug, Clone)]
pub struct CompiledPattern {
    /// Placeholder occurrences in source order.
    occurrences: Vec<PlaceholderOccurrence>,
    /// Distinct placeholder names in first-seen order.
    distinct: Vec<String>,
}

/// One placeholder occurrence as the binding view reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceholderOccurrence {
    /// Placeholder identifier.
    pub name: String,
    /// Optional type hint.
    pub hint: Option<String>,
    /// Byte offset of the opening brace.
    pub start: usize,
    /// Byte offset of the closing brace.
    pub end: usize,
}

impl CompiledPattern {
    /// Build a stand-in projection with one placeholder named `name`.
    fn single(name: &str) -> Self {
        let occurrence = PlaceholderOccurrence {
            name: name.to_owned(),
            hint: None,
            start: 0,
            end: name.len() + 2,
        };
        Self {
            occurrences: vec![occurrence],
            distinct: vec![name.to_owned()],
        }
    }

    /// Placeholder occurrences in source order.
    fn occurrences(&self) -> &[PlaceholderOccurrence] { &self.occurrences }

    /// Distinct placeholder names in first-seen order.
    fn distinct_names(&self) -> impl Iterator<Item = &str> {
        self.distinct.iter().map(String::as_str)
    }

    /// Compile a pattern; the stand-in rejects every pattern.
    fn compile(_pattern: &str) -> Result<Self, PatternError> { Err(PatternError::Invalid) }
}

use derive::{Allocation, allocate};
use facts::{ParameterFacts, ParameterRole, parameter_requests_placeholder, role_can_consume};
use pattern::PatternBinding;
use step_pattern::{Spelling, compare_key, is_explicit_pattern, spell_step_pattern};

/// A small fixed table of valid Rust identifiers exercising underscore runs.
const NAME_TABLE: [&str; 8] = [
    "param", "_param", "__param", "___param", "_", "__", "a", "_a",
];

/// Choose one name from the table by a symbolic index.
fn symbolic_name() -> &'static str {
    let index: usize = kani::any();
    kani::assume(index < NAME_TABLE.len());
    NAME_TABLE[index]
}

/// Choose an explicit literal from a fixed table.
const LITERAL_TABLE: [Option<&str>; 7] = [
    None,
    Some(""),
    Some(" "),
    Some("\t"),
    Some("x"),
    Some(" a "),
    Some("   "),
];

/// Choose one literal from the table by a symbolic index.
fn symbolic_literal() -> Option<&'static str> {
    let index: usize = kani::any();
    kani::assume(index < LITERAL_TABLE.len());
    LITERAL_TABLE[index]
}

/// An explicit empty literal stays explicit; missing or blank literals infer.
///
/// The decision is read from the production `is_explicit_pattern` predicate and
/// the `Spelling` discriminant, both of which avoid string equality on the
/// symbolic literal (CBMC models `memcmp` poorly at short lengths).
#[kani::proof]
#[kani::unwind(20)]
fn explicit_empty_stays_explicit() {
    let literal = symbolic_literal();
    let spelling = spell_step_pattern("user_logs_in", literal);
    match literal {
        Some(text) if text.is_empty() => assert!(
            matches!(spelling, Spelling::Explicit(ref kept) if kept.is_empty()),
            "an explicit empty literal stays explicit and empty"
        ),
        Some(text) if text.trim().is_empty() => assert!(
            matches!(spelling, Spelling::Inferred(_)),
            "a non-empty blank literal infers"
        ),
        Some(_) => assert!(
            matches!(spelling, Spelling::Explicit(_)),
            "a non-blank literal stays explicit"
        ),
        None => assert!(
            matches!(spelling, Spelling::Inferred(_)),
            "a missing literal infers"
        ),
    }
    // Non-vacuity: both the explicit-empty and blank branches above have a
    // witness among the table's literals.
    assert!(
        is_explicit_pattern(""),
        "the empty literal is classified explicit"
    );
    assert!(
        !is_explicit_pattern(" ") && !is_explicit_pattern("\t"),
        "blank literals are classified inferable"
    );
}

/// The comparison key removes at most one leading underscore.
#[kani::proof]
#[kani::unwind(20)]
fn compare_key_removes_at_most_one_underscore() {
    let name = symbolic_name();
    let key = compare_key(name);
    let name_bytes = name.as_bytes();
    let key_bytes = key.as_bytes();
    assert!(
        name_bytes.len() >= key_bytes.len(),
        "the key cannot be longer than the name"
    );
    let removed = name_bytes.len() - key_bytes.len();
    assert!(removed <= 1, "at most one underscore may be removed");
    // Every byte of the key is the corresponding byte of the name shifted by
    // `removed`; the slice comparison is bytewise to avoid char decoding.
    let mut index = 0;
    while index < key_bytes.len() {
        assert!(
            key_bytes[index] == name_bytes[index + removed],
            "the key keeps the name bytes after the removed underscore"
        );
        index += 1;
    }
    let starts_underscore = name_bytes.first() == Some(&b'_');
    if starts_underscore {
        assert!(
            removed == 1,
            "a leading underscore is the removed character"
        );
    } else {
        assert!(
            removed == 0,
            "a name without a leading underscore is unchanged"
        );
    }
    if starts_underscore && name_bytes.get(1) == Some(&b'_') {
        assert!(
            key_bytes.first() == Some(&b'_'),
            "a double underscore keeps one"
        );
        assert!(removed == 1, "only the first underscore goes");
    }
}

/// Decide by primitive bytes whether `left == right`.
///
/// `String` equality reaches `memcmp`, which CBMC cannot check without
/// unwinding the libc loop; comparing the bytes directly keeps the harness
/// self-contained.
fn text_eq(left: &str, right: &str) -> bool {
    let a = left.as_bytes();
    let b = right.as_bytes();
    if a.len() != b.len() {
        return false;
    }
    let mut index = 0;
    while index < a.len() {
        if a[index] != b[index] {
            return false;
        }
        index += 1;
    }
    true
}

/// An excluded parameter role can never consume a placeholder, even when its
/// name matches the placeholder literally.
#[kani::proof]
#[kani::unwind(40)]
fn excluded_role_cannot_consume_a_placeholder() {
    let parameter_name = symbolic_name();
    let excluded = ParameterFacts::identifier(parameter_name).with_role(ParameterRole::Excluded);
    let named = ParameterFacts::identifier(parameter_name).with_role(ParameterRole::NamedCapture);
    assert!(
        !role_can_consume(excluded.role()),
        "an excluded role is never allowed to consume a placeholder"
    );
    assert!(
        role_can_consume(named.role()),
        "a named capture role may consume a placeholder"
    );
    // Non-vacuity witness: the same literal name in the two roles. The name
    // query (requests) ignores roles, so only the role gate stops the
    // excluded capture from claiming the placeholder.
    let witness_excluded = ParameterFacts::identifier("value").with_role(ParameterRole::Excluded);
    let witness_named = ParameterFacts::identifier("value").with_role(ParameterRole::NamedCapture);
    assert!(
        witness_named.requests("value"),
        "the witness named capture requests its literal placeholder"
    );
    assert!(
        witness_excluded.requests("value") && !role_can_consume(witness_excluded.role()),
        "the witness excluded parameter is refused by its role despite matching the name"
    );
    let binding = PatternBinding::from_compiled(&CompiledPattern::single("value"));
    assert!(
        binding.occurrence_count() == 1,
        "the witness pattern carries one placeholder occurrence"
    );
    // Exercise the production single-lookup derivation with the matching
    // excluded parameter: the placeholder must stay unclaimed. The same input
    // with a NamedCapture role is the successful-claim control, so the
    // assertion is not vacuous. The full `derive_bindings` entry point builds
    // and drops `Vec<String>` claim bookkeeping, which exceeds CBMC's heap
    // budget; `requested_placeholder` runs the same `ParameterRole` gate, and
    // the full allocation path is covered by the oracle proptest in
    // `binding/oracle_props.rs`.
    let binding = PatternBinding::from_compiled(&CompiledPattern::single("value"));
    let mut excluded_claimed: Vec<String> = Vec::new();
    let mut excluded_bundle = false;
    let excluded_allocation =
        allocate(&binding, &witness_excluded, &mut excluded_claimed, &mut excluded_bundle);
    assert!(
        matches!(excluded_allocation, Allocation::Unbound),
        "the production allocation must leave the matching placeholder unclaimed for an excluded parameter"
    );
    assert!(
        excluded_claimed.is_empty(),
        "the excluded parameter must claim no placeholder"
    );
    let mut named_claimed: Vec<String> = Vec::new();
    let mut named_bundle = false;
    let named_allocation =
        allocate(&binding, &witness_named, &mut named_claimed, &mut named_bundle);
    assert!(
        matches!(named_allocation, Allocation::Placeholder(_)),
        "the named-capture control must claim the matching placeholder"
    );
    assert!(
        named_claimed.len() == 1 && text_eq(named_claimed.first().map_or("", String::as_str), "value"),
        "the named-capture control records the claimed placeholder"
    );
}

/// A named capture claims a placeholder exactly when its comparison key equals
/// the literal placeholder name.
#[kani::proof]
#[kani::unwind(20)]
fn named_capture_uses_the_shared_comparison_key() {
    let placeholder = symbolic_name();
    let parameter_name = symbolic_name();
    let claims = parameter_requests_placeholder(parameter_name, None, placeholder);
    let key = compare_key(parameter_name);
    assert!(
        claims == text_eq(key, placeholder),
        "a named capture claims exactly the literal placeholder matching its key"
    );
    // An explicit name equal to the placeholder is always a claim.
    let explicit_claims = parameter_requests_placeholder("renamed", Some(placeholder), placeholder);
    assert!(
        explicit_claims == text_eq(placeholder, placeholder),
        "an explicit name equal to the placeholder claims it"
    );
    // An explicit name is compared verbatim, never through `compare_key`: it
    // claims the key spelling only when the explicit text itself equals it.
    let explicit_on_key = parameter_requests_placeholder("renamed", Some(placeholder), key);
    assert!(
        explicit_on_key == text_eq(placeholder, key),
        "an explicit name is compared literally, not through the comparison key"
    );
}
