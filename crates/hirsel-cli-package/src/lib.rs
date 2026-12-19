#[macro_use]
extern crate hirsel_cli_output;

pub mod apps;
pub(crate) mod assets;
pub mod dependencies;
pub mod package_add;
pub mod package_audit;
pub mod package_update;
pub mod progress;
pub mod receipt;
pub mod registry_publish;
pub mod revision;

#[cfg(feature = "publication-fixtures")]
#[allow(dead_code, unused_imports)]
pub mod registry_laws;
