use super::*;
use crate::{TcpKernelAllowance, TcpSettings, TcpSocketState};
use hirsel_core_net::tcp_options::TcpOptions;
use std::os::unix::net::UnixStream;

#[test]
fn tcp_settings_and_busy_poll_us_parsing() {
    use super::plan::{NetworkSettings, SettingsRefusal};

    let default = NetworkSettings::read(b"host_v1.Network()").unwrap();
    assert_eq!(
        default.tcp,
        TcpSettings {
            kernel_bytes: 134_217_728
        }
    );
    assert_eq!(default.busy_poll_us, 0);

    let custom = NetworkSettings::read(
        b"host_v1.Network(net: Some(NetSettings(busy_poll_us: Some(50000))), tcp: Some(TcpSettings(kernel_bytes: Some(2097152))))",
    )
    .unwrap();
    assert_eq!(custom.tcp.kernel_bytes, 2_097_152);
    assert_eq!(custom.busy_poll_us, 50_000);

    let zero_tcp =
        NetworkSettings::read(b"host_v1.Network(tcp: Some(TcpSettings(kernel_bytes: Some(0))))")
            .unwrap();
    assert_eq!(zero_tcp.tcp.kernel_bytes, 0);

    let over = NetworkSettings::read(
        b"host_v1.Network(net: Some(NetSettings(busy_poll_us: Some(50001))))",
    );
    assert_eq!(
        over,
        Err(SettingsRefusal::Range {
            field: "host.net.busy_poll_us",
            value: 50_001,
            min: 0,
            max: 50_000,
        })
    );
}

#[test]
fn tcp_kernel_allowance_reserves_refuses_and_refunds_across_socket_transfer() {
    let allowance = Arc::new(TcpKernelAllowance::new(2_097_152, 131_072, 16_384));
    assert_eq!(allowance.available(), 2_097_152);

    // Over-budget explicit request fails with zero leaked reservation.
    assert!(TcpKernelAllowance::reserve_arc(&allowance, 1_500_000, 1_000_000).is_none());
    assert_eq!(allowance.available(), 2_097_152);

    // Zero limit refuses default and explicit opens.
    let zero = Arc::new(TcpKernelAllowance::new(0, 1, 0));
    assert!(TcpKernelAllowance::reserve_arc(&zero, 0, 0).is_none());
    assert!(TcpKernelAllowance::reserve_arc(&zero, 4096, 4096).is_none());

    // Reserve explicit buffers, attach to a reactor socket, transfer across Units, and close once.
    let charge = TcpKernelAllowance::reserve_arc(&allowance, 65_536, 32_768).unwrap();
    assert_eq!(charge.bytes(), 98_304);
    assert_eq!(allowance.available(), 2_097_152 - 98_304);

    let mut opts = TcpOptions::defaults();
    opts.nodelay = false;
    opts.notsent_lowat = 16_384;
    opts.recv_bytes = 65_536;
    opts.send_bytes = 32_768;

    let (sock, _peer) = UnixStream::pair().unwrap();
    let mut source = Sockets::default();
    let src_key = source.insert(sock.into()).unwrap();
    source.set_tcp_state(
        src_key,
        TcpSocketState {
            options: opts,
            charge: Some(charge),
        },
    );
    assert_eq!(source.tcp_options(src_key), Some(opts));
    assert_eq!(source.tcp_charge_bytes(src_key), Some(98_304));

    let transfer = source.detach(src_key).unwrap();
    // Moving into SocketTransfer neither double-charges nor prematurely refunds.
    assert_eq!(allowance.available(), 2_097_152 - 98_304);

    let mut dest = Sockets::default();
    let _ = dest.poller().unwrap();
    let dst_key = dest.attach(transfer).unwrap();
    assert_eq!(dest.tcp_options(dst_key), Some(opts));
    assert_eq!(dest.tcp_charge_bytes(dst_key), Some(98_304));
    assert_eq!(allowance.available(), 2_097_152 - 98_304);

    // Split halves keep the charge until the final half closes.
    let (r, w) = dest.split(dst_key);
    assert!(!dest.release(r));
    assert_eq!(allowance.available(), 2_097_152 - 98_304);
    assert!(dest.release(w));
    assert_eq!(allowance.available(), 2_097_152);

    // Dropping a SocketTransfer mid-transit refunds exactly once.
    let (sock2, _peer2) = UnixStream::pair().unwrap();
    let charge2 = TcpKernelAllowance::reserve_arc(&allowance, 0, 0).unwrap();
    assert_eq!(charge2.bytes(), 131_072 + 16_384);
    assert_eq!(allowance.available(), 2_097_152 - 147_456);
    let key2 = source.insert(sock2.into()).unwrap();
    source.set_tcp_state(
        key2,
        TcpSocketState {
            options: TcpOptions::defaults(),
            charge: Some(charge2),
        },
    );
    let in_transit = source.detach(key2).unwrap();
    assert_eq!(allowance.available(), 2_097_152 - 147_456);
    drop(in_transit);
    assert_eq!(allowance.available(), 2_097_152);
}
