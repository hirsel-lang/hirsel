//! Terminal operations on a lent writer.
use super::*;
use hirsel_core_net::tcp_options::{OPTION_UNSUPPORTED, RECORDING_UNSUPPORTED};

/// Cut one dedicated origin writer. The set's sole owner serializes this
/// with send, commit and writable processing. No operation yields or waits
/// for output space. Removing the name invalidates retries before unlend
/// forgets any queued wake and shuts down the socket's write direction.
///
/// The owner must fence its own pending work before reusing a name, and
/// independently withdraw the reader. A multiplexed leg is not a socket.
///
/// # Safety
/// A running task's context and its exclusively borrowed live shared receive.
/// The named writer, if present, must not carry unrelated exchanges.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_host_shared_abort_writer(
    context: *mut Context,
    shared: u64,
    name: u64,
    _site: u64,
) -> Outcome {
    // SAFETY: the owner pins the set, its files and each registered half.
    unsafe {
        hirsel_rt_kernel::process::deny_describe_capability(context);
        let set = set_of(shared);
        let files = set.files;
        let writer = set.writers.get(&name);
        if tcp_info::recording_active_for(files, writer.map(|w| w.carrier)) {
            return other_code(RECORDING_UNSUPPORTED);
        }
        let Some(writer) = writer else {
            return crate::os_net::error(libc::ENOENT);
        };
        let carrier = writer.carrier;
        let base = carrier & !3;
        // A provider can still own a pending send. Its release message
        // cannot witness a local cut. Leave unsupported owners intact.
        if writer.served.is_some()
            || !matches!(
                (*files).tcp_routes.get(&base).map(|route| route.origin),
                Some(TcpOrigin::Connected(_) | TcpOrigin::Accepted(_))
            )
        {
            return other_code(OPTION_UNSUPPORTED);
        }
        #[cfg(feature = "sim-world")]
        if (*files).sim_sockets.contains_key(&base) {
            return other_code(OPTION_UNSUPPORTED);
        }
        set.writers.remove(&name);
        if let Some(stream) = (*files).tls_sessions.get_mut(&base) {
            // Keep the terminal session until the last half closes. Otherwise
            // a surviving layered reader could read raw ciphertext.
            stream.discard();
        }
        (*files).tls_writes.remove(&base);
        unlend(files, carrier, carrier);
        Outcome::default()
    }
}

/// # Safety
/// A live shared receive.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_host_shared_remove_writer(
    _context: *mut Context,
    shared: u64,
    name: u64,
    _site: u64,
) -> Outcome {
    // SAFETY: the task pins its run's files.
    unsafe {
        let set = set_of(shared);
        let Some(writer) = set.writers.remove(&name) else {
            return crate::os_net::error(libc::ENOENT);
        };
        set.drop_writer(name, writer);
        Outcome::default()
    }
}

impl Set {
    /// Ordinary removal and set destruction share the graceful close path.
    pub(super) unsafe fn drop_writer(&mut self, name: u64, writer: Writer) {
        let carrier = writer.carrier;
        let files = self.files;
        // SAFETY: the set owned this half and the run pins its files.
        unsafe {
            if let Some(sender) = writer.served {
                self.remove_served_writer(name, carrier, sender);
                return;
            }
            #[cfg(feature = "sim-world")]
            if let Some(&sim_id) = (*files).sim_sockets.get(&(carrier & !3)) {
                self.sim.remove_writer(sim_id, name);
                hirsel_rt_kernel::sim_hooks::net_release(sim_id, (carrier & 3) as u8);
                return;
            }
            (*files).tls_writes.remove(&(carrier & !3));
            if let Some(source) = source(files, carrier) {
                if let Some(stream) = (*files).tls_sessions.get_mut(&(source & !3)) {
                    stream.shutdown((*files).sockets.fd(source));
                }
                unlend(files, carrier, source);
            } else {
                (*files).tcp_routes.remove(&(carrier & !3));
            }
        }
    }
}

unsafe fn unlend(files: *mut host_file::Files, carrier: u64, source: u64) {
    // SAFETY: the set owns this live reactor half through release.
    unsafe {
        if (*files).sockets.shared_unlend(source) {
            (*files).tcp_routes.remove(&(carrier & !3));
            (*files).tls_sessions.remove(&(source & !3));
        }
    }
}
