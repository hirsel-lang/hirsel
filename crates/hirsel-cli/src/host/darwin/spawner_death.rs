//! Darwin's dev worker watches its parent process, not the spawning thread,
//! so a test child needs nothing armed to model it.
use std::process::Command;

pub(crate) fn arm(_command: &mut Command) {}
