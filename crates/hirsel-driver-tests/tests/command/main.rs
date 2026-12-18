hirsel_guard::install!();

mod laws;
mod packages;

#[path = "../support/command.rs"]
mod command;

use command::{PackageLaw, capture, hirsel};
