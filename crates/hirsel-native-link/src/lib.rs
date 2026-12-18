mod input;
pub use input::input_definitions;
pub mod executable;
pub mod incremental_link;
pub mod link_closure;
pub mod module_link;
pub mod native_debug;
pub mod protected;

#[cfg(test)]
hirsel_guard::install!();

pub mod link_identity;

#[cfg(test)]
mod native_images;
