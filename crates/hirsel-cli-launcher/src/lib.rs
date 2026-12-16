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

pub mod sizing {
    use hirsel_core_driver::CheckProduct;
    use hirsel_core_ids::{DefPath, encoding};
    use serde_json::Value;

    pub struct Evidence {
        pub json: Value,
        pub lines: Vec<String>,
        pub root_limit: Option<u64>,
    }

    type Error = Box<dyn std::error::Error>;

    pub fn read(raw: &[u8]) -> Result<Evidence, Error> {
        let bytes = hirsel_core_eval::validate::run_program(
            "hirsel.sizing-evidence.v1",
            include_bytes!(concat!("../sizing-evidence.", "ir")),
            include_bytes!(concat!("../sizing-evidence.", "digest")),
            raw.to_vec(),
        )
        .map_err(|error| -> Error { error.into() })?;
        match bytes.split_first() {
            Some((0, payload)) => {
                let (json_text, lines, root_limit): (String, Vec<String>, Option<u64>) =
                    encoding::read_fixed(payload)?;
                Ok(Evidence {
                    json: serde_json::from_str(&json_text)?,
                    lines,
                    root_limit,
                })
            }
            Some((1, message)) => Err(std::str::from_utf8(message)?.to_owned().into()),
            _ => Err("invalid sizing evidence result".into()),
        }
    }

    pub fn check(
        product: &CheckProduct,
        entry: &DefPath,
        triple: &str,
        root: Option<u64>,
    ) -> Result<Evidence, Error> {
        let raw = product.sizing_evidence(entry, triple, root)?;
        read(&raw)
    }

    #[cfg(test)]
    mod tests {
        use super::read;

        #[test]
        fn sealed_sizing_evidence_decodes_requires_and_refuses_malformed() {
            let mut raw = Vec::new();
            raw.extend_from_slice(&1u32.to_le_bytes());
            raw.extend_from_slice(&1u32.to_le_bytes());
            raw.extend_from_slice(&8u32.to_le_bytes());
            raw.extend_from_slice(b"app.main");
            raw.extend_from_slice(&10u32.to_le_bytes());
            raw.extend_from_slice(b"root_limit");
            let ev = read(&raw).expect("requires proof should decode");
            assert_eq!(ev.root_limit, None);
            assert_eq!(ev.lines, vec!["app.main requires root_limit"]);
            assert_eq!(ev.json["status"], "requires");
            assert_eq!(ev.json["requires"][0]["path"], "app.main");
            assert_eq!(ev.json["requires"][0]["input"], "root_limit");

            let err = read(&9u32.to_le_bytes())
                .err()
                .expect("unknown tag must fail");
            assert_eq!(err.to_string(), "unknown sizing evidence tag");
        }
    }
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
