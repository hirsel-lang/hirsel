#[macro_use]
extern crate hirsel_cli_output;

pub mod apps;
pub mod assets;
pub mod dependencies;
pub mod package_add;
pub mod package_audit;
pub mod package_update;
pub mod progress;
pub mod receipt;
pub mod registry_publish;
pub mod revision;
pub mod vendor;

#[cfg(feature = "publication-fixtures")]
#[allow(dead_code, unused_imports)]
pub mod registry_laws;
