#![cfg_attr(not(test), deny(clippy::disallowed_methods))]
#![cfg_attr(test, allow(clippy::disallowed_methods))]

#[cfg(test)]
#[macro_use(eprintln)]
extern crate hirsel_guard;

#[cfg(test)]
mod finite;

#[cfg(test)]
mod checked_file;
#[cfg(test)]
mod child_env;
#[cfg(test)]
pub mod describe;
#[cfg(test)]
pub mod fd_message;
#[cfg(test)]
mod fixtures;
#[cfg(test)]
pub mod host;
#[cfg(test)]
mod launch_config;
#[cfg(test)]
pub mod launch_settings;
#[cfg(test)]
pub mod launcher;
#[cfg(test)]
mod packed_writer;
pub mod native_kit {
    pub mod installed;
    #[cfg(test)]
    pub mod operation;
}
#[cfg(test)]
pub mod operator;
#[cfg(test)]
pub mod operator_cli;
#[cfg(test)]
pub mod sealed_store;
#[cfg(test)]
pub mod tape_cli;
#[cfg(test)]
pub mod toolchain;

#[cfg(test)]
use hirsel_core_ids::encoding;
#[cfg(test)]
use std::io;

#[cfg(test)]
pub(crate) fn install_settings_validator() {
    unsafe extern "C" {
        fn __hirsel_settings_bind();
    }
    // SAFETY: the test harness links hirsel-core-rt and hirsel-data-decode-component.
    unsafe { __hirsel_settings_bind() };
}

#[cfg(test)]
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

#[cfg(test)]
fn plan(name: &'static str, input: Vec<u8>) -> Result<Vec<u8>, String> {
    static FIXTURE: std::sync::Once = std::sync::Once::new();
    FIXTURE.call_once(|| {
        if let Some(compiler) = dev_test_driver() {
            hirsel_compiler::plans::install(
                hirsel_compiler::plans::Plans::installed(&compiler)
                    .expect("plans beside HIRSEL_DEV_TEST_DRIVER"),
            );
        }
    });
    hirsel_compiler::plans::run(name, input)
}

#[cfg(test)]
fn packed_place(verb: &'static str, input: Vec<u8>) -> Result<Vec<u8>, String> {
    packed_place_with(verb, &[], input)
}

#[cfg(test)]
fn packed_place_with(
    verb: &'static str,
    extra: &[&str],
    input: Vec<u8>,
) -> Result<Vec<u8>, String> {
    packed_place_stream(verb, extra, move |out| out.write_all(&input))
}

#[cfg(test)]
fn packed_place_stream(
    verb: &'static str,
    extra: &[&str],
    write: impl FnOnce(&mut dyn io::Write) -> io::Result<()> + Send,
) -> Result<Vec<u8>, String> {
    static FIXTURE: std::sync::Once = std::sync::Once::new();
    FIXTURE.call_once(|| {
        if let Some(compiler) = dev_test_driver() {
            hirsel_compiler::plans::install_packed_place(
                hirsel_compiler::plans::Plans::packed_place(&compiler)
                    .expect("hirsel-packed-place beside HIRSEL_DEV_TEST_DRIVER"),
            );
        }
    });
    hirsel_compiler::plans::packed_place_stream(verb, extra, write)
}

#[cfg(test)]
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

#[cfg(test)]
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

#[cfg(test)]
fn sizing_root_limit(raw: &[u8]) -> Result<Option<u64>, Box<dyn std::error::Error>> {
    let bytes = plan("sizing-evidence", raw.to_vec())?;
    match bytes.split_first() {
        Some((0, payload)) => {
            let (json, _, root_limit): (String, Vec<String>, Option<u64>) =
                encoding::read_fixed(payload)?;
            serde_json::from_str::<serde_json::Value>(&json)?;
            Ok(root_limit)
        }
        Some((1, message)) => Err(std::str::from_utf8(message)?.to_owned().into()),
        _ => Err("invalid sizing evidence result".into()),
    }
}

#[cfg(test)]
hirsel_guard::install!();
#[cfg(all(test, hirsel_fault_laws))]
mod fault;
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
