#![cfg_attr(not(test), deny(clippy::disallowed_methods))]
#![cfg_attr(test, allow(clippy::disallowed_methods))]

#[macro_use]
extern crate hirsel_cli_output;

mod checked_file;
mod child_env;
mod packed_writer;
pub use child_env::compiler_command;
#[doc(hidden)]
pub use packed_writer::run_packed_writer;
pub mod describe;
pub mod dev_client;
pub mod dev_telemetry;
pub mod driver_release;
pub mod fd_message;
pub mod fleet_dev;
pub mod host;
pub mod incident;
pub mod launch_settings;
pub mod launcher;
pub mod native_kit;
pub mod operator;
pub mod operator_cli;
pub mod owner_publications;
pub mod sealed_store;
pub mod secret_cli;
pub mod sizing;
pub mod tape_cli;
pub mod toolchain;

use hirsel_core_ids::{DefPath, encoding};
use std::io;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum AwsEndpointClass {
    Aws,
    Other,
    Refused,
}

pub(crate) fn aws_endpoint_class(endpoint: &str, aws_region: &str) -> io::Result<AwsEndpointClass> {
    let facts = encoding::encode_fixed(&(endpoint, aws_region))?;
    let bytes = hirsel_core_eval::validate::run_program(
        "hirsel.aws-endpoint.v1",
        include_bytes!(concat!("../aws-endpoint.", "ir")),
        include_bytes!(concat!("../aws-endpoint.", "digest")),
        facts,
    )
    .map_err(io::Error::other)?;
    match bytes.as_slice() {
        [0] => Ok(AwsEndpointClass::Aws),
        [1] => Ok(AwsEndpointClass::Other),
        [2] => Ok(AwsEndpointClass::Refused),
        _ => Err(io::Error::other("invalid aws endpoint classification")),
    }
}

// Both replay and compiler requests use this pinned program. Only a
// successful library lookup returns a record. All misses return a message.
fn suggestion(facts: Vec<u8>) -> io::Result<Vec<u8>> {
    let bytes = hirsel_core_eval::validate::run_program(
        "hirsel.suggestions.v1",
        include_bytes!(concat!("../suggestions.", "ir")),
        include_bytes!(concat!("../suggestions.", "digest")),
        facts,
    )
    .map_err(io::Error::other)?;
    match bytes.split_first() {
        Some((0, _)) => Ok(bytes),
        Some((1, message)) => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            std::str::from_utf8(message)
                .map_err(io::Error::other)?
                .to_owned(),
        )),
        _ => Err(io::Error::other("invalid suggestion result")),
    }
}

pub fn definition_refusal(
    written: &str,
    candidates: impl IntoIterator<Item = DefPath>,
) -> io::Error {
    let form = hirsel_pkg::package_manifest::name::definition(written)
        .is_none()
        .then_some(hirsel_cli_args::DEFINITION_PATH_FORM);
    let request = || {
        let mut facts = encoding::encode_fixed(&(0u8, written, format!("{written:?}"), form))?;
        for path in candidates {
            encoding::write_fixed_vec(&mut facts, &(path.to_string(), &path.0.name))?;
        }
        suggestion(facts)
    };
    request()
        .err()
        .unwrap_or_else(|| io::Error::other("expected definition refusal"))
}

pub fn library_guidance<'a>(
    name: &str,
    rules: impl Iterator<Item = &'a str>,
) -> io::Result<(String, Vec<String>, Option<String>)> {
    let modules =
        |sources: &[hirsel_bundled::LibrarySource]| sources.iter().map(|s| s.1).collect::<Vec<_>>();
    let mut facts = encoding::encode_fixed(&(
        1u8,
        name,
        name.to_lowercase(),
        modules(hirsel_bundled::SOURCES),
        modules(hirsel_bundled::STD_SOURCES),
    ))?;
    for id in rules {
        encoding::write_fixed_vec(&mut facts, &(id, id.to_lowercase()))?;
    }
    encoding::read_fixed(&suggestion(facts)?[1..])
}

#[cfg(test)]
hirsel_guard::install!();
#[cfg(test)]
use hirsel_test_platform::openat2_required;
#[cfg(hirsel_fault_laws)]
pub mod fault;
#[cfg(test)]
mod native_kit_direct_laws;
#[cfg(test)]
mod native_kit_laws;
#[cfg(test)]
mod native_kit_shell_fill_laws;
#[cfg(test)]
mod native_kit_shell_image_laws;
#[cfg(test)]
mod native_kit_shell_laws;
#[cfg(test)]
mod sealed_laws;
