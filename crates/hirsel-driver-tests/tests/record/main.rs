hirsel_guard::install!();

mod cli;
#[path = "../support/command.rs"]
mod command;
mod cores;
mod protected_mapping;
mod protected_tests;
#[path = "../support/record_only.rs"]
mod record_only;
mod replay;
mod runtime;
#[path = "../support/mod.rs"]
mod support;
mod units;
