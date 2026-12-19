hirsel_guard::install!();

#[path = "compute_admission/packet_fixture.rs"]
mod packet_fixture;

use hirsel_core_driver::{
    CheckRequest, Driver, Meter,
    compute::{ComputeKit, ComputeProfile},
    package,
};
use hirsel_core_ids::DefPath;
