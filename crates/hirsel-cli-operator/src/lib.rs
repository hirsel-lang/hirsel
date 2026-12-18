#![cfg_attr(not(test), deny(clippy::disallowed_methods))]
#![cfg_attr(test, allow(clippy::disallowed_methods))]

#[macro_use]
extern crate hirsel_cli_output;

use hirsel_cli_launcher::{dev_client, launch_settings, launcher, operator, sizing, tape_cli};

pub mod operator_cli;

#[cfg(test)]
hirsel_guard::install!();
#[cfg(test)]
use hirsel_test_platform::openat2_required;

/// A compiler identity for tests that pass one through without checking it.
#[cfg(test)]
const TEST_COMPILER: hirsel_core_ids::CompilerIdentity =
    hirsel_core_ids::CompilerIdentity::new(hirsel_core_ids::ContentHash([0xc1; 32]));
