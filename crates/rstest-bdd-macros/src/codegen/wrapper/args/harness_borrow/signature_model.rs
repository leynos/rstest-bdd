//! Signature rendering and the real-`RefCell` oracle shared by E1, E2, and P1.
//!
//! One rendered signature is a real `fn` source over the spellings the
//! classifier recognizes; verifying it means classifying the source and
//! comparing the result with the real-`RefCell` oracle, including the
//! diagnostic's span and named parameters. Returning a description instead of
//! asserting lets both the exhaustive test and the property test report the
//! failing signature. The oracle acquires the same borrows in parameter order
//! and holds every guard until it has scanned the whole signature, exactly as
//! the generated wrapper does (ADR-0012, lemma L1).

use std::{
    cell::{Ref, RefCell, RefMut},
    collections::HashSet,
};

use super::{super::extract_args, BorrowConflict, HarnessAccess};

/// A held guard, of either kind.
///
/// The payload is never read: holding the guard in the vector is what keeps
/// the borrow alive until the scan finishes, and dropping it is what releases
/// the borrow. Each field therefore carries its own dead-code expectation,
/// which is about storage, not use.
enum Guard<'a> {
    /// A shared borrow.
    Shared(
        #[expect(dead_code, reason = "the guard is held only to keep the borrow alive")]
        Ref<'a, u32>,
    ),
    /// An exclusive borrow.
    Exclusive(
        #[expect(dead_code, reason = "the guard is held only to keep the borrow alive")]
        RefMut<'a, u32>,
    ),
}

/// Acquire `requests` in order on one real `RefCell`, holding every guard.
///
/// Reports the parameter at which the real cell first refuses and the first
/// harness request, matching the kernel's witness.
pub(super) fn oracle(requests: &[Option<HarnessAccess>]) -> Option<BorrowConflict> {
    let cell = RefCell::new(0_u32);
    let mut guards: Vec<Guard<'_>> = Vec::new();
    let mut first: Option<usize> = None;
    for (index, request) in requests.iter().enumerate() {
        let Some(request) = request else {
            continue;
        };
        let earlier = *first.get_or_insert(index);
        match request {
            HarnessAccess::Shared => match cell.try_borrow() {
                Ok(guard) => guards.push(Guard::Shared(guard)),
                Err(_) => {
                    return Some(BorrowConflict {
                        request: index,
                        earlier,
                    });
                }
            },
            HarnessAccess::Exclusive => match cell.try_borrow_mut() {
                Ok(guard) => guards.push(Guard::Exclusive(guard)),
                Err(_) => {
                    return Some(BorrowConflict {
                        request: index,
                        earlier,
                    });
                }
            },
        }
    }
    None
}

/// One spelling of a step parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Letter {
    /// A mutable ordinary fixture.
    Ordinary,
    /// `Harness<Ctx>`.
    Harness,
    /// `Harness<'_, Ctx>`.
    HarnessElided,
    /// `HarnessMut<Ctx>`.
    HarnessMut,
    /// The marker on `&Ctx`.
    MarkerShared,
    /// The marker on `&mut Ctx`.
    MarkerExclusive,
    /// The marker on an owned `Ctx`.
    MarkerOwned,
    /// The legacy key on `&Ctx`.
    LegacyShared,
    /// The legacy key on `&mut Ctx`.
    LegacyExclusive,
    /// The legacy key on an owned `Ctx`.
    LegacyOwned,
    /// The parameter name that is the reserved key.
    ParameterNamed,
    /// The `#[from]` opt-out on a type that looks like an extractor.
    OptOut,
}

/// Every letter of the alphabet.
pub(super) const LETTERS: [Letter; 12] = [
    Letter::Ordinary,
    Letter::Harness,
    Letter::HarnessElided,
    Letter::HarnessMut,
    Letter::MarkerShared,
    Letter::MarkerExclusive,
    Letter::MarkerOwned,
    Letter::LegacyShared,
    Letter::LegacyExclusive,
    Letter::LegacyOwned,
    Letter::ParameterNamed,
    Letter::OptOut,
];

impl Letter {
    /// The access mode this spelling contributes.
    pub(super) const fn mode(self) -> Option<HarnessAccess> {
        match self {
            Self::Ordinary | Self::OptOut => None,
            Self::Harness
            | Self::HarnessElided
            | Self::MarkerShared
            | Self::MarkerOwned
            | Self::LegacyShared
            | Self::LegacyOwned => Some(HarnessAccess::Shared),
            Self::HarnessMut
            | Self::MarkerExclusive
            | Self::LegacyExclusive
            | Self::ParameterNamed => Some(HarnessAccess::Exclusive),
        }
    }

    /// Render the parameter at `index`.
    fn render(self, index: usize) -> String {
        let name = format!("p{index}");
        match self {
            Self::Ordinary => format!("{name}: &mut World"),
            Self::Harness => format!("{name}: Harness<Ctx>"),
            Self::HarnessElided => format!("{name}: Harness<'_, Ctx>"),
            Self::HarnessMut => format!("{name}: HarnessMut<Ctx>"),
            Self::MarkerShared => format!("#[harness_context] {name}: &Ctx"),
            Self::MarkerExclusive => format!("#[harness_context] {name}: &mut Ctx"),
            Self::MarkerOwned => format!("#[harness_context] {name}: Ctx"),
            Self::LegacyShared => {
                format!("#[from(rstest_bdd_harness_context)] {name}: &Ctx")
            }
            Self::LegacyExclusive => {
                format!("#[from(rstest_bdd_harness_context)] {name}: &mut Ctx")
            }
            Self::LegacyOwned => {
                format!("#[from(rstest_bdd_harness_context)] {name}: Ctx")
            }
            Self::ParameterNamed => String::from("rstest_bdd_harness_context: &mut Ctx"),
            Self::OptOut => format!("#[from(other_{index})] other_{index}: Harness<Foo>"),
        }
    }
}

/// The label the conflict diagnostic uses for a parameter.
pub(super) fn label(letters: &[Letter], index: usize) -> String {
    match letters.get(index) {
        Some(Letter::ParameterNamed) => String::from("rstest_bdd_harness_context"),
        _ => format!("p{index}"),
    }
}

/// Render one signature and the byte offset of each parameter's label.
pub(super) fn render(letters: &[Letter]) -> (String, Vec<usize>) {
    let params: Vec<String> = letters
        .iter()
        .enumerate()
        .map(|(index, letter)| letter.render(index))
        .collect();
    let prefix = "fn step(";
    let body = params.join(", ");
    let source = format!("{prefix}{body}) {{}}");
    let mut offsets = Vec::new();
    let mut position = prefix.len();
    for (index, param) in params.iter().enumerate() {
        let target = label(letters, index);
        let within = param.find(&target).unwrap_or(0);
        offsets.push(position + within);
        position += param.len() + ", ".len();
    }
    (source, offsets)
}

/// Whether the signature may be rendered (`ParameterNamed` at most once).
pub(super) fn is_rendered(letters: &[Letter]) -> bool {
    letters
        .iter()
        .filter(|letter| **letter == Letter::ParameterNamed)
        .count()
        <= 1
}

/// Classify one signature and compare it with the oracle.
///
/// Returns a description of the first mismatch, or `Ok(())` when the
/// classifier accepts exactly the compatible signatures and reports the
/// oracle's witness.
pub(super) fn verify(letters: &[Letter]) -> Result<(), String> {
    let modes: Vec<Option<HarnessAccess>> = letters.iter().map(|letter| letter.mode()).collect();
    let expected = oracle(&modes);
    let (source, offsets) = render(letters);
    let mut func: syn::ItemFn = syn::parse_str(&source)
        .map_err(|err| format!("rendered signature should parse ({source}): {err}"))?;
    let mut placeholders = HashSet::new();
    let result = extract_args(&mut func, &mut placeholders);
    match expected {
        None => result
            .map(|_| ())
            .map_err(|err| format!("compatible signature {source} was refused: {err}")),
        Some(conflict) => {
            let err: syn::Error = match result {
                Err(err) => err,
                Ok(_) => return Err(format!("conflicting signature {source} was accepted")),
            };
            let check = SignatureContext {
                letters,
                source: &source,
                offsets: &offsets,
                conflict,
            };
            check.verify_names(&err.to_string())?;
            check.verify_span(&err)
        }
    }
}

/// One rendered signature's diagnostic checks.
struct SignatureContext<'a> {
    /// The spellings that produced the signature.
    letters: &'a [Letter],
    /// The rendered function source.
    source: &'a str,
    /// The byte offset of each parameter's label.
    offsets: &'a [usize],
    /// The conflict the oracle expects.
    conflict: BorrowConflict,
}

impl SignatureContext<'_> {
    /// Require the diagnostic to name both conflicting parameters.
    fn verify_names(&self, message: &str) -> Result<(), String> {
        for index in [self.conflict.request, self.conflict.earlier] {
            let expected = label(self.letters, index);
            if !message.contains(&format!("`{expected}`")) {
                return Err(format!(
                    "the diagnostic should name `{expected}` for {}: {message}",
                    self.source
                ));
            }
        }
        Ok(())
    }

    /// Require the diagnostic to sit on the signature line, at the request's
    /// label.
    fn verify_span(&self, err: &syn::Error) -> Result<(), String> {
        if err.span().start().line != 1 {
            return Err(format!(
                "the diagnostic should be on the signature line for {}",
                self.source
            ));
        }
        let expected_column = self
            .offsets
            .get(self.conflict.request)
            .copied()
            .unwrap_or(0);
        if err.span().start().column != expected_column {
            let request = label(self.letters, self.conflict.request);
            return Err(format!(
                concat!(
                    "the diagnostic should be spanned at `{request}` (column ",
                    "{expected_column}) for {}, got column {}",
                ),
                self.source,
                err.span().start().column,
                request = request,
                expected_column = expected_column,
            ));
        }
        Ok(())
    }
}
