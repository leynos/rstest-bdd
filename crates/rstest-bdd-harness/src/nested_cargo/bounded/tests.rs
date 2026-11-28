//! The tree-ending helper must not be able to stall the fallback kill.

use std::{
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use super::end_tree_with;

#[test]
fn a_stalled_killer_does_not_stop_the_direct_child_being_killed_and_reaped() {
    let mut child = Command::new("sleep")
        .arg("30")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("sleep is available on this platform");
    // A killer that never finishes in time: only its own bound can end it.
    let mut killer = Command::new("sleep");
    killer.arg("30");
    let started = Instant::now();
    end_tree_with(&mut child, killer, Duration::from_millis(200));
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "the killer's wait must be bounded: {:?}",
        started.elapsed()
    );
    assert!(
        child.try_wait().expect("the child can be polled").is_some(),
        "the direct child must have been killed and reaped"
    );
}
