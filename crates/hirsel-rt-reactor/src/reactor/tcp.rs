//! Per-socket TCP option metadata and kernel buffer charge accessors on `Sockets`.
use super::Sockets;
use crate::TcpSocketState;
use hirsel_core_net::tcp_options::TcpOptions;

impl Sockets {
    /// Attach TCP option metadata and kernel buffer charge to a live native TCP descriptor.
    pub fn set_tcp_state(&mut self, key: u64, state: TcpSocketState) {
        self.record_mut(key).tcp = Some(state);
    }

    /// Stored `TcpOptions` for a native TCP socket or listener (`None` for Unix/pipe/terminal).
    pub fn tcp_options(&self, key: u64) -> Option<TcpOptions> {
        self.record(key).tcp.as_ref().map(|state| state.options)
    }

    /// Mutable stored `TcpOptions` for live single-field updates (`tcp_set_option`).
    pub fn tcp_options_mut(&mut self, key: u64) -> Option<&mut TcpOptions> {
        self.record_mut(key)
            .tcp
            .as_mut()
            .map(|state| &mut state.options)
    }

    /// Reserved `host.tcp.kernel_bytes` charge held by this native TCP socket, if any.
    pub fn tcp_charge_bytes(&self, key: u64) -> Option<u64> {
        self.record(key)
            .tcp
            .as_ref()
            .and_then(|state| state.charge.as_ref())
            .map(crate::TcpKernelCharge::bytes)
    }
}
