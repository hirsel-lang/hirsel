use std::io;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;

pub(in crate::launcher) enum Route<'a> {
    Holder(Option<&'a str>),
    Reader(&'a str),
}

impl Route<'_> {
    pub(super) fn attach(self, transfer: u64, generation: u64, sockets_max: u64) -> Vec<u8> {
        let (role, key) = match self {
            Self::Holder(key) => (0, key.unwrap_or_default()),
            Self::Reader(key) => (1, key),
        };
        let mut order = vec![1];
        for word in [transfer, generation, sockets_max, role] {
            order.extend_from_slice(&word.to_le_bytes());
        }
        order.extend_from_slice(key.as_bytes());
        order
    }
}

impl super::Ingress {
    /// Give the ingress its end of the Fleet route stream. A later stream replaces it.
    pub(in crate::launcher) fn fleet_stream(&mut self, stream: &UnixStream) -> io::Result<u64> {
        let Some(running) = self.running.as_mut().filter(|r| r.confirmed) else {
            return Err(io::ErrorKind::NotConnected.into());
        };
        let transfer = self.next_transfer;
        running.start.transfer(transfer, &[stream.as_fd()])?;
        self.next_transfer += 1;
        let mut order = vec![12];
        order.extend_from_slice(&transfer.to_le_bytes());
        running.order(&order);
        Ok(transfer)
    }
}
