//! P3 S1 Law 1 (Closing F11): `tls.accept` never silently overwrites `TCP_NOTSENT_LOWAT`.
use super::*;
use hirsel_core_net::tcp_options::{TcpOptions, TcpOptionsAbi};

#[cfg(not(target_vendor = "apple"))]
const TCP_NOTSENT_LOWAT: i32 = libc::TCP_NOTSENT_LOWAT;
#[cfg(target_vendor = "apple")]
const TCP_NOTSENT_LOWAT: i32 = 0x201;

fn get_notsent_lowat(fd: i32) -> u32 {
    let mut value = 0i32;
    let mut len = size_of::<i32>() as libc::socklen_t;
    // SAFETY: live descriptor and writable int output.
    let rc = unsafe {
        libc::getsockopt(
            fd,
            libc::IPPROTO_TCP,
            TCP_NOTSENT_LOWAT,
            (&raw mut value).cast(),
            &mut len,
        )
    };
    assert_eq!(rc, 0, "getsockopt(TCP_NOTSENT_LOWAT) failed");
    let raw = value as u32;
    if raw == u32::MAX { 0 } else { raw }
}

#[test]
fn p3_s1_tls_accept_leaves_notsent_lowat_unchanged_and_explicit_listen_with_applies_16384() {
    let mut run = Run::new();

    // 1. Default listener (`notsent_lowat == 0`): TLS accept must NOT mutate TCP_NOTSENT_LOWAT.
    let default_server = run.serving();
    let c1 = client(default_server.port, Some("alpha.test"), &[b"http/1.1"]);
    let key1 = run.take(&default_server, &c1);
    let hello1 = run.hello(key1);
    assert_eq!(hello1.error, IoError::OK);
    let leaf = fixture("alpha.der");
    let secret = run.serving_key("alpha", b"tls_serve");
    let accepted1 = run.serve(hello1.value, &[&leaf], secret, &[b"http/1.1"]);
    assert_eq!(accepted1.error, IoError::OK);
    let fd1 = run.files.sockets.fd(accepted1.value);
    assert_eq!(
        get_notsent_lowat(fd1),
        0,
        "F11: tls.accept must not silently set TCP_NOTSENT_LOWAT = 16384"
    );
    run.release_halves(accepted1.value);
    let _ = c1.peer.joined().unwrap();
    unsafe { hirsel_core_socket_drop(&raw mut *run.context, default_server.listener) };

    // 2. Explicit `listen_with(..., notsent_lowat: 16384)`: accepted TLS socket observes 16384.
    let mut opts = TcpOptions::defaults();
    opts.notsent_lowat = 16_384;
    let abi = TcpOptionsAbi::encode(&opts, 0);
    let explicit = unsafe {
        hirsel_core_host_listen_with(
            &raw mut *run.context,
            run.net,
            0,
            0,
            0x7f000001,
            0,
            8,
            &abi,
            1,
        )
    };
    assert_eq!(explicit.error, IoError::OK);
    let explicit_server = Server {
        listener: explicit.value,
        port: explicit.port,
    };
    let c2 = client(explicit_server.port, Some("alpha.test"), &[b"http/1.1"]);
    let key2 = run.take(&explicit_server, &c2);
    let hello2 = run.hello(key2);
    assert_eq!(hello2.error, IoError::OK);
    let secret2 = run.serving_key("alpha", b"tls_serve");
    let accepted2 = run.serve(hello2.value, &[&leaf], secret2, &[b"http/1.1"]);
    assert_eq!(accepted2.error, IoError::OK);
    let fd2 = run.files.sockets.fd(accepted2.value);
    assert_eq!(
        get_notsent_lowat(fd2),
        16_384,
        "explicit listen_with(notsent_lowat: 16384) must propagate through accept and tls.accept"
    );
    run.release_halves(accepted2.value);
    let _ = c2.peer.joined().unwrap();
    unsafe { hirsel_core_socket_drop(&raw mut *run.context, explicit_server.listener) };
}
