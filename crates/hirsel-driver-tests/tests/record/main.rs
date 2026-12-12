hirsel_guard::install!();

mod cli;
#[path = "../support/command.rs"]
mod command;
mod cores;
#[path = "../support/record_only.rs"]
mod record_only;
mod replay;
mod runtime;
#[path = "../support/mod.rs"]
mod support;
mod units;
