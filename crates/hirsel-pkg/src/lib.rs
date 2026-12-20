#![cfg_attr(not(test), deny(clippy::disallowed_methods))]
#![cfg_attr(test, allow(clippy::disallowed_methods))]

pub mod bundled {
    include!(concat!(env!("OUT_DIR"), "/bundled.rs"));
}
pub mod exec_binding;
mod fs;
pub mod grant;

pub mod installed;
#[cfg(test)]
mod installed_bindings;
pub mod origin;
pub mod package_content;
pub mod package_dir;
pub mod package_files;
pub mod package_lock;
pub mod package_manifest;
pub mod package_store;
pub mod package_workspace;
pub mod publication_closure;
pub mod root_evidence;
mod system_libraries;
pub mod zstd;

#[cfg(test)]
hirsel_guard::install!();
