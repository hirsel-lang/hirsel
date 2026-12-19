use contract::{Refusal, Result};
use hirsel_pkg_registry::registry_fetch::now;
use hirsel_pkg_registry::registry_verify::decimal;

pub mod apps;
pub mod contract;
mod signer;
mod wire;

type Failure = Box<dyn std::error::Error>;
const METADATA_LIMIT: usize = 1 << 20;

fn hex(bytes: &[u8]) -> String {
    hirsel_core_ids::hex::encode(bytes)
}

fn trust(error: impl std::fmt::Display) -> Refusal {
    Refusal::trust(error)
}
