use crate::launch_settings::HostPolicy;
use crate::operator::Bounds;
use hirsel_code_admission::AdmissionLimits;
use std::{io, path::Path};

pub fn to_wire(limits: &AdmissionLimits, policy: HostPolicy, state: &Path) -> io::Result<Bounds> {
    let state = state
        .to_str()
        .ok_or_else(|| io::Error::other("non-UTF-8 host state path"))?;
    Ok(Bounds {
        recipe_bytes: limits.recipe_bytes as u64,
        closure_objects: limits.closure_objects as u64,
        object_bytes: limits.object_bytes,
        decoded_bytes: limits.decoded_bytes as u64,
        members: limits.members as u64,
        edges: limits.edges as u64,
        source_bytes: policy.source_bytes,
        manifest_bytes: policy.manifest_bytes,
        reply_bytes: policy.reply_bytes,
        state: state.into(),
        target: hirsel_pack::TARGET.triple().into(),
    })
}
