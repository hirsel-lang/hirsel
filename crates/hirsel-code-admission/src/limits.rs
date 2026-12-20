use super::AdmissionLimits;
use hirsel_core_ir::decode::{DecodeBudget, DecodeLimits};
use std::time::Instant;

/// Local loading still parses disk input under CA4's decoder. Size limits
/// follow the process allowance. Bound recursive decoder stack use explicitly.
pub fn local_admission_limits() -> AdmissionLimits {
    AdmissionLimits {
        recipe_bytes: usize::MAX,
        closure_objects: usize::MAX,
        object_bytes: u64::MAX,
        decoded_bytes: usize::MAX,
        members: usize::MAX,
        edges: usize::MAX,
        nesting: 512,
        outstanding: 0,
        timeout: None,
    }
}

/// The budget for re-reading code this host already holds. The admission envelope
/// governs only new admissions (launch.md), so a re-read is bounded by the decoder
/// nesting, each object's listed length and the process allowance.
pub fn local_budget() -> DecodeBudget {
    budget(&local_admission_limits(), None)
}

pub const DECODER_NESTING: usize = hirsel_core_ir::decode::NESTING;

pub fn control_limits() -> AdmissionLimits {
    AdmissionLimits {
        recipe_bytes: 16 << 20,
        closure_objects: 196_608,
        object_bytes: 2 << 30,
        decoded_bytes: 2 << 30,
        members: 65_536,
        edges: 4 << 20,
        nesting: DECODER_NESTING,
        outstanding: 196_608,
        timeout: None,
    }
}

pub fn budget(limits: &AdmissionLimits, deadline: Option<Instant>) -> DecodeBudget {
    DecodeBudget::new(DecodeLimits {
        bytes: limits.decoded_bytes,
        members: limits.members,
        slots: limits.edges,
        depth: limits.nesting,
        deadline,
    })
}
