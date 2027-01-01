//! Step-pattern lexing and compilation helpers.
//!
//! `kernel` owns the byte-level placeholder scan shared with the Verus proof
//! tree, and `lexer` turns a pattern into tokens by delegating placeholder
//! boundaries to it. `compiler` assembles the anchored regex from those
//! tokens, `placeholder` parses the hint grammar the scan reports, and
//! `compiled` exposes the single validated [`CompiledPattern`] value that
//! macros, the runtime and the language server consume.

mod compiled;
mod compiler;
pub(crate) mod kernel;
pub mod lexer;
mod placeholder;
#[cfg(test)]
pub(crate) mod test_support;

pub use compiled::{CompiledPattern, PlaceholderOccurrence};
pub use compiler::build_regex_from_pattern;

#[cfg(test)]
mod tests {
    //! Unit tests for the pattern module surface.

    use std::fmt::Display;

    use super::build_regex_from_pattern;
    use crate::{PatternError, compile_regex_from_pattern};

    fn expect_ok<T, E: Display>(result: Result<T, E>, context: &str) -> T {
        match result {
            Ok(value) => value,
            Err(err) => panic!("{context}: {err}"),
        }
    }

    fn expect_err<T, E: Display>(result: Result<T, E>, context: &str) -> E {
        match result {
            Ok(_) => panic!("{context}: expected error"),
            Err(err) => err,
        }
    }

    #[test]
    fn compiles_literal_patterns() {
        let src = expect_ok(
            build_regex_from_pattern("Given a step"),
            "pattern should compile",
        );
        assert_eq!(src, "^Given a step$");
    }

    #[test]
    fn errors_on_unbalanced_braces() {
        let err = expect_err(build_regex_from_pattern("broken {"), "pattern should fail");
        assert!(err.to_string().contains("unbalanced braces"));
    }

    #[test]
    fn compiles_regex_from_pattern_successfully() {
        let regex = expect_ok(
            compile_regex_from_pattern("Given {value}"),
            "pattern should compile",
        );
        assert_eq!(regex.as_str(), "^Given (.+?)$");
    }

    #[test]
    fn surfaces_regex_compilation_errors() {
        let heavy_pattern = format!("prefix {}", "{value:f64}".repeat(20_000));
        let err = expect_err(
            compile_regex_from_pattern(&heavy_pattern),
            "pattern should be too large",
        );
        assert!(matches!(
            err,
            PatternError::Regex(regex::Error::CompiledTooBig(_))
        ));
    }

    #[test]
    fn falls_back_to_lazy_match_for_unknown_type_hints() {
        let regex = expect_ok(
            compile_regex_from_pattern("Value is {x:unknown}"),
            "unknown type should compile with lazy fallback",
        );
        assert_eq!(regex.as_str(), "^Value is (.+?)$");
    }
}
