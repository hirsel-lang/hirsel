use hirsel_core_ids::{CompilerIdentity, ContentHash};

mod host;

const CHECKER_BYTES: [u8; 32] = *include_bytes!(concat!("../checker.", "digest"));
#[cfg(not(hirsel_check_identity))]
const X86_CLOSURE: Option<ContentHash> = Some(ContentHash(*include_bytes!(concat!(
    "../x86-closure.",
    "digest"
))));
#[cfg(hirsel_check_identity)]
const X86_CLOSURE: Option<ContentHash> = None;

/// This compiler, whose checked images record the checker's identity: the
/// same closure over the bundle every host shares (PKG §10). The two are equal
/// on a host whose bundle adds nothing to the shared one. Only the linking compiler
/// carries the closure the launcher's FFI-3 reviews qualify.
pub const IDENTITY: CompilerIdentity =
    CompilerIdentity::checked_as(ContentHash(host::COMPILER), ContentHash(CHECKER_BYTES))
        .reviewing(X86_CLOSURE);

#[cfg(test)]
hirsel_guard::install!();
