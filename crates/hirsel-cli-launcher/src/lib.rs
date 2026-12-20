#![cfg_attr(not(test), deny(clippy::disallowed_methods))]
#![cfg_attr(test, allow(clippy::disallowed_methods))]

#[cfg(test)]
#[macro_use(eprintln)]
extern crate hirsel_guard;

#[cfg(test)]
mod fixtures;
#[cfg(test)]
pub mod host;
#[cfg(test)]
pub mod launcher;
pub mod native_kit {
    pub mod installed;
    #[cfg(test)]
    pub mod operation;
}
#[cfg(test)]
pub mod operator_cli;

#[cfg(test)]
hirsel_guard::install!();
#[cfg(test)]
mod native_kit_direct_laws;
#[cfg(test)]
mod native_kit_laws;
#[cfg(test)]
mod native_kit_shell_image_laws;
#[cfg(test)]
mod sealed_laws;
