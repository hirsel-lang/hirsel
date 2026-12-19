#[cfg(test)]
hirsel_guard::install!();

use hirsel_meter as meter;

mod bounded;
pub mod executable;
mod store;
pub use store::*;
