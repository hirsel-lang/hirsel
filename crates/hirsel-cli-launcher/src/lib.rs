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

pub fn run_saved_plan(input: Vec<u8>) -> Result<Vec<u8>, String> {
    hirsel_core_eval::validate::run_program(
        "hirsel.saved-plan.v1",
        include_bytes!(concat!("../saved-plan.", "ir")),
        include_bytes!(concat!("../saved-plan.", "digest")),
        input,
    )
}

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

pub(crate) fn apply_child_network_settings(
    command: &mut std::process::Command,
    scratch: &std::path::Path,
    allowances: Option<&crate::operator::NetAllowances>,
) -> io::Result<()> {
    if let Some(a) = allowances
        && (a.tcp_kernel_bytes > 0
            || a.udp_kernel_bytes > 0
            || a.busy_poll_us > 0
            || a.hw_timestamps)
    {
        let path = write_child_network_settings(
            scratch,
            std::env::var_os("HIRSEL_NETWORK_SETTINGS").as_deref(),
            a,
        )?;
        command.env("HIRSEL_NETWORK_SETTINGS", path);
    }
    Ok(())
}

pub(crate) fn write_child_network_settings(
    scratch: &std::path::Path,
    inherited: Option<&std::ffi::OsStr>,
    allowances: &crate::operator::NetAllowances,
) -> io::Result<std::path::PathBuf> {
    use hirsel_config_schema::{Config, Limits, host_v1};
    let doc = match inherited {
        Some(path) => host_v1::Network::read(&std::fs::read(path)?, Limits::default())
            .map_err(|err| io::Error::other(format!("read HIRSEL_NETWORK_SETTINGS: {err}")))?,
        None => host_v1::Network {
            net: None,
            credentials: None,
            tls: None,
            udp: None,
            tcp: None,
        },
    };
    let facts = encoding::encode_fixed(&(
        doc.net.as_ref().map(|n| {
            (
                n.udp_batch,
                n.udp_bytes,
                n.completions,
                n.poll_order.as_ref().map(|p| match p {
                    host_v1::PollOrder::Rotating => 0u8,
                    host_v1::PollOrder::RotatingGroupsFirst => 1u8,
                }),
                n.busy_poll_us,
                n.hw_timestamps,
                n.tx_stamp_queue,
                n.tx_stamp_batch,
            )
        }),
        doc.credentials.as_ref().map(|c| c.imds_ttl_s),
        doc.tls
            .as_ref()
            .map(|t| (t.alpn_count, t.ticket_cache, t.committed_ciphertext)),
        doc.udp.as_ref().map(|u| {
            (
                u.kernel_bytes,
                u.backend.as_ref().map(|b| match b {
                    host_v1::UdpBackend::Auto => 0u8,
                    host_v1::UdpBackend::Epoll => 1u8,
                    host_v1::UdpBackend::IoUring => 2u8,
                    host_v1::UdpBackend::Kqueue => 3u8,
                }),
                u.ingress_measure,
                u.group_measure,
            )
        }),
        doc.tcp.as_ref().map(|t| t.kernel_bytes),
        (
            allowances.tcp_kernel_bytes,
            allowances.udp_kernel_bytes,
            allowances.busy_poll_us,
            allowances.hw_timestamps,
        ),
    ))?;
    let rendered = hirsel_core_eval::validate::run_program(
        "hirsel.net-allowances.v1",
        include_bytes!(concat!("../net-allowances.", "ir")),
        include_bytes!(concat!("../net-allowances.", "digest")),
        facts,
    )
    .map_err(io::Error::other)?;
    let path = scratch.join("network-settings.hcfg");
    std::fs::write(&path, rendered)?;
    Ok(path)
}

pub(crate) mod fleet_settings {
    use hirsel_core_ids::encoding;
    use std::env;

    type Error = Box<dyn std::error::Error>;

    fn run(facts: Vec<u8>) -> Result<Vec<u8>, Error> {
        let bytes = hirsel_core_eval::validate::run_program(
            "hirsel.fleet-settings.v1",
            include_bytes!(concat!("../fleet-settings.", "ir")),
            include_bytes!(concat!("../fleet-settings.", "digest")),
            facts,
        )
        .map_err(|error| -> Error { error.into() })?;
        match bytes.split_first() {
            Some((0, payload)) => Ok(payload.to_vec()),
            Some((1, message)) => Err(std::str::from_utf8(message)?.to_owned().into()),
            _ => Err("invalid fleet settings result".into()),
        }
    }

    pub(crate) fn count(id: u8, var: &str) -> Result<u32, Error> {
        let text = env::var(var).ok();
        Ok(encoding::read_fixed(&run(encoding::encode_fixed(&(
            0u8,
            id,
            text.as_deref(),
        ))?)?)?)
    }

    pub(crate) fn controller_env_names() -> Result<String, Error> {
        Ok(encoding::read_fixed(&run(vec![4u8])?)?)
    }

    pub(crate) fn controller_bucket() -> Result<Option<[String; 4]>, Error> {
        let vars = [
            "HIRSEL_FLEET_BUCKET_ENDPOINT",
            "HIRSEL_FLEET_BUCKET_REGION",
            "HIRSEL_FLEET_BUCKET_NAME",
            "HIRSEL_FLEET_BUCKET_PREFIX",
        ]
        .map(|name| env::var(name).ok());
        Ok(encoding::read_fixed(&run(encoding::encode_fixed(&(
            3u8, vars,
        ))?)?)?)
    }

    pub(crate) fn score_thresholds() -> Result<(u32, u32), Error> {
        let prefer = env::var("HIRSEL_FLEET_PLACE_SCORE_PREFER_PPM").ok();
        let max = env::var("HIRSEL_FLEET_PLACE_SCORE_MAX_PPM").ok();
        Ok(encoding::read_fixed(&run(encoding::encode_fixed(&(
            1u8,
            prefer.as_deref(),
            max.as_deref(),
        ))?)?)?)
    }

    pub(crate) fn move_limits() -> Result<[Option<u32>; 2], Error> {
        let read = |name| match env::var(name) {
            Ok(text) => (1u8, text),
            Err(env::VarError::NotPresent) => (0u8, String::new()),
            Err(env::VarError::NotUnicode(_)) => (2u8, String::new()),
        };
        let outbox = read("HIRSEL_PLACE_MOVE_MAX_OUTBOX");
        let history = read("HIRSEL_PLACE_MOVE_MAX_HISTORY");
        Ok(encoding::read_fixed(&run(encoding::encode_fixed(&(
            2u8, outbox, history,
        ))?)?)?)
    }

    #[cfg(test)]
    pub(crate) fn parse_move_limit(slot: u8, text: &str) -> Result<u32, Error> {
        let (outbox, history) = if slot == 0 {
            ((1u8, text), (0u8, ""))
        } else {
            ((0u8, ""), (1u8, text))
        };
        let [o, h]: [Option<u32>; 2] =
            encoding::read_fixed(&run(encoding::encode_fixed(&(2u8, outbox, history))?)?)?;
        Ok(if slot == 0 { o } else { h }.unwrap())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn sealed_fleet_settings_enforces_counts_and_thresholds() {
            for (id, default, min, max) in [
                (0u8, 7u32, 1u32, 3650u32),
                (1, 64, 1, 1_048_576),
                (2, 64, 1, 1_048_576),
                (3, 64, 1, 1024),
                (4, 64, 1, 4096),
                (5, 1, 1, 64),
                (6, 10, 0, 1000),
                (7, 10_000, 1, 600_000),
                (8, 3600, 60, 86_400),
            ] {
                let eval = |v: Option<&str>| -> Result<u32, Error> {
                    Ok(encoding::read_fixed(&run(encoding::encode_fixed(&(
                        0u8, id, v,
                    ))?)?)?)
                };
                assert_eq!(eval(None).unwrap(), default);
                assert_eq!(eval(Some("")).unwrap(), default);
                assert_eq!(eval(Some(&min.to_string())).unwrap(), min);
                assert_eq!(eval(Some(&max.to_string())).unwrap(), max);
                assert!(eval(Some(&(max + 1).to_string())).is_err());
            }
            let (prefer, max): (u32, u32) = encoding::read_fixed(
                &run(encoding::encode_fixed(&(1u8, None::<&str>, None::<&str>)).unwrap()).unwrap(),
            )
            .unwrap();
            assert_eq!((prefer, max), (1_000_000, 2_000_000));
            assert!(
                run(encoding::encode_fixed(&(1u8, Some("500"), Some("499"))).unwrap()).is_err()
            );
            assert_eq!(
                controller_env_names().unwrap(),
                "HIRSEL_FLEET_BUCKET_ENDPOINT HIRSEL_FLEET_BUCKET_REGION HIRSEL_FLEET_BUCKET_NAME HIRSEL_FLEET_BUCKET_PREFIX"
            );
        }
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
