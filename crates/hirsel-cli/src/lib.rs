#![cfg_attr(not(test), deny(clippy::disallowed_methods))]
#![cfg_attr(test, allow(clippy::disallowed_methods))]

#[macro_use]
extern crate hirsel_cli_output;

pub mod app_bundle;
mod app_cli;
pub mod app_dev;
#[path = "cache_worker.rs"]
mod cache_cli;
pub mod call;
mod coverage;
mod definition_path;
mod discovery_http;
pub mod docs;
pub(crate) mod eval;
#[cfg(hirsel_fault_laws)]
pub fn arm_faults(args: &mut Vec<String>) -> std::io::Result<()> {
    hirsel_test_platform::fault::arm_test_fixture(args)?;
    hirsel_launch::resolver::arm(args)?;
    hirsel_pkg::fs::arm_lock_faults(args)?;
    hirsel_cli_launcher::fault::arm_dev(args)
}
mod front_cli;
mod host;
mod info;
mod search;
pub use hirsel_cli_launcher::{describe, incident, owner_publications};
pub(crate) use hirsel_cli_launcher::{
    launch_settings, launcher, operator, secret_cli, sizing, tape_cli, toolchain,
};
pub(crate) use hirsel_cli_operator::operator_cli;
mod inspect;
mod language_server;
mod link_only;
#[cfg(test)]
mod lsp_laws;
mod native_cli;
#[path = "place_starter/mod.rs"]
pub(crate) mod place_starter;
mod prof_command;
pub mod request;
pub mod sdk_command;

pub(crate) const NO_RESIDENT_VARIABLE: &str = "HIRSEL_NO_RESIDENT";
mod test_reporter;
use test_reporter as test_output;
mod verdict_cli;

#[cfg(test)]
hirsel_guard::install!();

#[cfg(test)]
mod native {
    pub(crate) mod tests;
}

#[cfg(test)]
use hirsel_test_platform::openat2_required;

pub use hirsel_cli_launcher::run_packed_writer;
#[doc(hidden)]
pub use launcher::pack_host::WorkspaceSettings as PackWorkspace;
pub use launcher::pack_host::run_worker as serve_packed_places;
pub use launcher::pack_host::{inspect_admitted_place, inspect_packed_place};
#[doc(hidden)]
pub use launcher::pack_host::{parse_retired_code_bytes, run_packed_prepare};

pub const WAKE_PHASES_FLAG: &str = hirsel_rt_kernel::wake_phases::FLAG;

pub fn enable_wake_phases_from_env() {
    hirsel_rt_kernel::wake_phases::enable_from_env();
}

pub fn enable_wake_phases() {
    hirsel_rt_kernel::wake_phases::enable(None);
}
#[cfg(test)]
use hirsel_cli_launcher::sealed_store;
#[cfg(test)]
mod cli_dx_tests;
#[cfg(test)]
mod front_laws;

/// An installed helper executable. In a managed generation `file` holds the
/// already-verified open descriptor so launch metadata reads and exec use it
/// without re-resolving `path`. Outside a managed generation `file` is `None`
/// and selection stays on the presence check.
pub(crate) struct InstalledHelper {
    pub(crate) path: std::path::PathBuf,
    pub(crate) file: Option<std::fs::File>,
}

impl InstalledHelper {
    pub(crate) fn command(&self) -> std::process::Command {
        match &self.file {
            Some(file) => hirsel_host_tools::release_command(file, &self.path),
            None =>
            {
                #[expect(
                    clippy::disallowed_methods,
                    reason = "the unmanaged helper runs in the operator's own session"
                )]
                std::process::Command::new(&self.path)
            }
        }
    }
}

/// The installed helper `name`. In a managed generation it is admitted only as
/// the open executable descriptor its authenticated inventory records.
pub(crate) fn installed_helper(
    installed: &hirsel_core_driver::installation::Installed,
    name: &str,
    input: &str,
) -> std::io::Result<InstalledHelper> {
    match hirsel_distribution::startup::generation_helper(&installed.root, name) {
        Ok(Some(helper)) => {
            let (path, file) = helper.into_parts();
            let file =
                crate::launcher::above_launch_slots(std::os::fd::AsRawFd::as_raw_fd(&file))?.into();
            Ok(InstalledHelper {
                path,
                file: Some(file),
            })
        }
        Ok(None) => Ok(InstalledHelper {
            path: toolchain::installed_input(installed.libexec(name), input)?,
            file: None,
        }),
        Err(failure) => Err(std::io::Error::other(format!(
            "{input}: {}",
            failure.detail
        ))),
    }
}
