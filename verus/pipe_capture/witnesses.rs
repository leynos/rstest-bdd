//! Non-vacuity witnesses for the pipe-capture kernel.

use vstd::prelude::{int, nat, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};

use crate::kernel::{Retention, Terminal};
use crate::spec::{is_complete_model, model_accepted, model_excess, model_len};

verus! {

/// An empty, fresh state has no excess and no terminal reason.
proof fn witness_empty_state() {
    let state = Retention {
        limit: 4,
        retained_len: 0,
        discarded_excess: false,
        terminal: None,
    };
    assert(model_accepted(state, 4, 0) == 0);
    assert(!model_excess(state, 4, 0));
    assert(!is_complete_model(None, false));
}

/// A stream below the limit admits every byte and stays complete after EOF.
proof fn witness_below_limit() {
    let state = Retention {
        limit: 8,
        retained_len: 2,
        discarded_excess: false,
        terminal: None,
    };
    assert(model_accepted(state, 8, 3) == 3);
    assert(model_len(state, 8, 3) == 5);
    assert(!model_excess(state, 8, 3));
    assert(is_complete_model(Some(Terminal::Eof), false));
}

/// A stream exactly at the limit admits its final read without excess.
proof fn witness_exact_limit() {
    let state = Retention {
        limit: 5,
        retained_len: 5,
        discarded_excess: false,
        terminal: None,
    };
    assert(model_accepted(state, 5, 0) == 0);
    assert(model_len(state, 5, 0) == 5);
    assert(!model_excess(state, 5, 0));
}

/// A stream one byte over the limit records excess and is incomplete.
proof fn witness_one_over_limit() {
    let state = Retention {
        limit: 5,
        retained_len: 5,
        discarded_excess: true,
        terminal: Some(Terminal::Eof),
    };
    assert(model_accepted(state, 5, 1) == 0);
    assert(model_excess(state, 5, 1));
    assert(!is_complete_model(Some(Terminal::Eof), true));
}

/// Read errors and deadlines are never complete.
proof fn witness_terminals() {
    assert(!is_complete_model(Some(Terminal::ReadError), false));
    assert(!is_complete_model(Some(Terminal::Deadline), false));
    assert(!is_complete_model(None, false));
}

}
