hirsel_guard::install!();

mod laws;
mod packages;
mod panic_trace;

#[path = "../support/command.rs"]
mod command;

use command::{PackageLaw, capture, hirsel};
