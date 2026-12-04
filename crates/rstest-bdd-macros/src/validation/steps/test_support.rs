//! Test-only access to shared step-registration state.

use rstest_bdd_patterns::MutexExt;

use super::REGISTERED;

/// Clear macro-registration state shared by external module tests.
pub(crate) fn clear_registered_steps_for_tests() { REGISTERED.lock_ignoring_poison().clear(); }
