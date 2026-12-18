use hirsel_core_driver::app::{Binding, Protocol};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndpointArg {
    pub consumer: String,
    pub slot: String,
    pub provider: String,
    pub export: String,
    pub address: String,
    pub protocol: Protocol,
    pub required: bool,
    pub source: Binding,
}

/// `DevResult(seq, Option[Child], String, Option[u64])`: the approved child, the refusal
/// text and the member's persisted Place number. A partial session reads the Place from here,
/// never from registration order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DevReply<C> {
    pub child: Option<C>,
    pub error: String,
    pub place: Option<u64>,
}

/// The keyed package dev Catalog of one `(workspace, App key)`. Each call is one request on
/// the private session; the sequence number belongs to the implementation.
pub trait Catalog {
    type Child: Clone;
    type Mode: Clone;
    fn register(&mut self, key: &str, listen: &str) -> std::io::Result<DevReply<Self::Child>>;
    fn launch(
        &mut self,
        key: &str,
        assembly: &[u8; 32],
        args: &[EndpointArg],
        mode: &Self::Mode,
    ) -> std::io::Result<DevReply<Self::Child>>;
}
