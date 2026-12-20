use super::super::{HostOp, TypeId};
use super::RtOp;

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Wait {
    Host(HostOp),
    Join { r: TypeId },
    ConnSend { item: TypeId },
    ConnReceive { item: TypeId },
}

impl Wait {
    pub fn row(self) -> RtOp {
        match self {
            Wait::Host(op) => RtOp::Host(op),
            Wait::Join { r } => RtOp::Join { r },
            Wait::ConnSend { item } => RtOp::ConnSend { item },
            Wait::ConnReceive { item } => RtOp::ConnReceive { item },
        }
    }
}
