use hirsel_rt_host::{net::hirsel_core_host_recv_bounded, os_net::ATTEMPTS};
use hirsel_rt_kernel::{
    Context,
    provider::{Buffer, IoError},
};

/// `NetError.NoSpace` as the host ABI delivers it.
pub(crate) const NO_SPACE: IoError = IoError { tag: 14, code: 0 };

/// A bounded receive's error, count and carrier length, with the host
/// attempts that receive made.
///
/// # Safety
/// As `hirsel_core_host_recv_bounded`.
pub(crate) unsafe fn recv_probe(
    context: *mut Context,
    key: u64,
    buffer: &mut Buffer,
    max_receive: u64,
    until: (u8, u64),
    site: u64,
) -> (IoError, u64, usize, usize) {
    ATTEMPTS.set(0);
    let out = unsafe {
        hirsel_core_host_recv_bounded(context, key, buffer, max_receive, until.0, until.1, 0, site)
    };
    (out.error, out.value, buffer.len, ATTEMPTS.get())
}
