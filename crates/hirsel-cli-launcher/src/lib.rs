#![cfg_attr(not(test), deny(clippy::disallowed_methods))]
#![cfg_attr(test, allow(clippy::disallowed_methods))]

#[macro_use(println, eprintln)]
extern crate hirsel_guard;

mod finite;

mod checked_file;
mod child_env;
#[cfg(test)]
mod fixtures;
mod packed_writer;
pub use child_env::compiler_command;
#[doc(hidden)]
pub use packed_writer::run_packed_writer;
pub mod describe;
pub mod dev_client;
pub mod dev_telemetry;
pub mod driver_release;
pub mod fd_message;
pub mod host;
pub mod incident;
mod launch_config;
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

#[cfg(test)]
pub(crate) fn install_settings_validator() {
    unsafe extern "C" {
        fn __hirsel_settings_bind();
    }
    // SAFETY: the test harness links hirsel-core-rt and hirsel-data-decode-component.
    unsafe { __hirsel_settings_bind() };
}

#[cfg(any(test, feature = "host-test-fixtures"))]
fn dev_test_driver() -> Option<std::path::PathBuf> {
    let driver = std::env::var_os("HIRSEL_DEV_TEST_DRIVER")?;
    Some(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("CARGO_MANIFEST_DIR names crates/<crate>")
            .join(driver)
            .canonicalize()
            .expect("HIRSEL_DEV_TEST_DRIVER"),
    )
}

pub fn plan(name: &'static str, input: Vec<u8>) -> Result<Vec<u8>, String> {
    #[cfg(any(test, feature = "host-test-fixtures"))]
    {
        static FIXTURE: std::sync::Once = std::sync::Once::new();
        FIXTURE.call_once(|| {
            if let Some(compiler) = dev_test_driver() {
                hirsel_compiler::plans::install(
                    hirsel_compiler::plans::Plans::installed(&compiler)
                        .expect("plans beside HIRSEL_DEV_TEST_DRIVER"),
                );
            }
        });
    }
    hirsel_compiler::plans::run(name, input)
}

pub fn packed_place(verb: &'static str, input: Vec<u8>) -> Result<Vec<u8>, String> {
    packed_place_with(verb, &[], input)
}

/// [`packed_place`] with the arguments `extra` after `verb`.
pub fn packed_place_with(
    verb: &'static str,
    extra: &[&str],
    input: Vec<u8>,
) -> Result<Vec<u8>, String> {
    packed_place_stream(verb, extra, move |out| out.write_all(&input))
}

/// Streaming variant of [`packed_place_with`] that writes directly to the child stdin pipe.
pub fn packed_place_stream(
    verb: &'static str,
    extra: &[&str],
    write: impl FnOnce(&mut dyn io::Write) -> io::Result<()> + Send,
) -> Result<Vec<u8>, String> {
    #[cfg(any(test, feature = "host-test-fixtures"))]
    {
        static FIXTURE: std::sync::Once = std::sync::Once::new();
        FIXTURE.call_once(|| {
            if let Some(compiler) = dev_test_driver() {
                hirsel_compiler::plans::install_packed_place(
                    hirsel_compiler::plans::Plans::packed_place(&compiler)
                        .expect("hirsel-packed-place beside HIRSEL_DEV_TEST_DRIVER"),
                );
            }
        });
    }
    hirsel_compiler::plans::packed_place_stream(verb, extra, write)
}

pub fn run_saved_plan(input: Vec<u8>) -> Result<Vec<u8>, String> {
    crate::plan("saved-plan", input)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum AwsEndpointClass {
    Aws,
    Other,
    Refused,
}

pub(crate) fn aws_endpoint_class(endpoint: &str, aws_region: &str) -> io::Result<AwsEndpointClass> {
    let facts = encoding::encode_fixed(&(endpoint, aws_region))?;
    let bytes = crate::plan("aws-endpoint", facts).map_err(io::Error::other)?;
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
    let rendered = crate::plan("net-allowances", facts).map_err(io::Error::other)?;
    let path = scratch.join("network-settings.hcfg");
    std::fs::write(&path, rendered)?;
    Ok(path)
}

pub(crate) mod fleet_settings {
    use hirsel_core_ids::encoding;
    use std::env;

    type Error = Box<dyn std::error::Error>;

    fn run(facts: Vec<u8>) -> Result<Vec<u8>, Error> {
        let bytes =
            crate::plan("fleet-settings", facts).map_err(|error| -> Error { error.into() })?;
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
}

// Definition-miss suggestions use this pinned program. All misses return a message.
fn suggestion(facts: Vec<u8>) -> io::Result<Vec<u8>> {
    let bytes = crate::plan("suggestions", facts).map_err(io::Error::other)?;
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

pub mod sizing {
    use hirsel_core_ids::encoding;
    use serde_json::Value;

    pub struct Evidence {
        pub json: Value,
        pub lines: Vec<String>,
        pub root_limit: Option<u64>,
    }

    type Error = Box<dyn std::error::Error>;

    pub fn read(raw: &[u8]) -> Result<Evidence, Error> {
        let bytes = crate::plan("sizing-evidence", raw.to_vec())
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
mod native_kit_shell_image_laws;
#[cfg(test)]
mod native_kit_shell_laws;
#[cfg(test)]
mod sealed_laws;
