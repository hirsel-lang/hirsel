#![cfg_attr(not(test), deny(clippy::disallowed_methods))]
#![cfg_attr(test, allow(clippy::disallowed_methods))]

#[cfg(test)]
#[macro_use(eprintln)]
extern crate hirsel_guard;

#[cfg(test)]
mod child_env;
#[cfg(test)]
pub mod fd_message;
#[cfg(test)]
mod fixtures;
#[cfg(test)]
pub mod host;
#[cfg(test)]
pub mod launch_settings;
#[cfg(test)]
pub mod launcher;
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
use hirsel_core_ids::encoding;
#[cfg(test)]
use std::io;

#[cfg(test)]
fn plan(name: &str, input: Vec<u8>) -> io::Result<Vec<u8>> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(
            std::env::var_os("HIRSEL_DEV_TEST_PLANS")
                .ok_or_else(|| io::Error::other("missing plans fixture"))?,
        );
    let mut child = Command::new(path)
        .arg(name)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let sent = child.stdin.take().unwrap().write_all(&input);
    let output = child.wait_with_output()?;
    sent?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "{name} exited with {}",
            output.status
        )));
    }
    Ok(output.stdout)
}

#[cfg(test)]
pub(crate) fn apply_child_network_settings(
    command: &mut std::process::Command,
    scratch: &std::path::Path,
    allowances: Option<&crate::launcher::session::NetAllowances>,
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
    allowances: &crate::launcher::session::NetAllowances,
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
    let rendered = crate::plan("net-allowances", facts)?;
    let path = scratch.join("network-settings.hcfg");
    std::fs::write(&path, rendered)?;
    Ok(path)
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
mod sealed_laws;
