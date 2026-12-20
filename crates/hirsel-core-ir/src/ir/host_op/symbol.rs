use super::HostOp;
use hirsel_core_ids::native_import;

impl HostOp {
    pub const fn returnable_symbol(self) -> Option<native_import::Symbol> {
        match self {
            Self::RecvBounded => Some(native_import::hirsel_core_host_recv_bounded_rec),
            Self::RecvReady => Some(native_import::hirsel_core_host_recv_ready_rec),
            Self::SendPair => Some(native_import::hirsel_core_host_send_pair_rec),
            _ => None,
        }
    }
}
