//! Silences expected step panics on the running thread only.
//!
//! The suite's generated plans include panicking steps: the runner catches
//! each panic and returns a failed outcome, which is the behaviour the
//! properties assert. The default panic hook would print a backtrace for every
//! one of those caught panics, flooding the log with output that looks like a
//! test failure.
//!
//! # Design
//!
//! A single delegating hook is installed once per process and consults a
//! thread-local flag. Only the thread that parked the flag has its panics
//! silenced; sibling tests on other threads still print their assertion
//! failures. That hook is never restored, so `panic::set_hook` and
//! `panic::take_hook` — both of which panic if called while panicking — are
//! reached only from the once-per-process install.
//!
//! The flag is a `const`-initialized, destructor-free `Cell<bool>`: a
//! thread-local whose initializer or destructor can run inside the hook would
//! risk a panic inside the hook, which aborts the process. This mirrors the
//! hook in `tests/runner_panics/mod.rs`, kept separate because an integration
//! target cannot share another target's test modules.

use std::{cell::Cell, panic, sync::Once};

/// Installs the delegating hook once per process.
static INSTALL: Once = Once::new();

thread_local! {
    /// Whether this thread's panics are currently silenced.
    static SILENT: Cell<bool> = const { Cell::new(false) };
}

/// Install the delegating hook, keeping the previous one.
fn install_hook() {
    INSTALL.call_once(|| {
        let previous = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            if !SILENT.with(Cell::get) {
                previous(info);
            }
        }));
    });
}

/// Restores the thread's previous silence state on drop.
struct Unsilence(bool);

impl Drop for Unsilence {
    fn drop(&mut self) { SILENT.with(|silent| silent.set(self.0)); }
}

/// Run `body` with this thread's panics silenced.
///
/// Use it only around a run that deliberately encounters a panicking step,
/// never around an assertion: a silenced assertion would hide its own
/// failure.
pub(crate) fn silenced<T>(body: impl FnOnce() -> T) -> T {
    install_hook();
    let previous = SILENT.with(|silent| silent.replace(true));
    let _unsilence = Unsilence(previous);
    body()
}
