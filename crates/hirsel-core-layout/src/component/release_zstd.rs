//! Private release_zstd/1 layout. Addresses are native 64-bit words on
//! each supported target. No Rust provider or codec field layout is shared.
use super::{STACK_LIMIT, STATE, STATUS};
use std::mem::{offset_of, size_of};

#[repr(C)]
pub struct Call {
    pub owner: u64,
    pub session: u64,
    pub src: u64,
    pub dst: u64,
    pub len: u64,
    pub cap: u64,
    pub pledge: u64,
    pub wire_limit: u64,
    pub plain_limit: u64,
    pub work_left: u64,
    pub op: u32,
    pub reserved: u32,
}

#[repr(C)]
pub struct Reply {
    pub session: u64,
    pub consumed: u64,
    pub produced: u64,
    pub size: u64,
    pub work_used: u64,
    pub status: u32,
    pub detail: u32,
}

const _: () = {
    assert!(size_of::<Call>() == 88 && size_of::<Reply>() == 48);
    assert!(offset_of!(Call, owner) == 0 && offset_of!(Call, session) == 8);
    assert!(offset_of!(Call, src) == 16 && offset_of!(Call, dst) == 24);
    assert!(offset_of!(Call, len) == 32 && offset_of!(Call, cap) == 40);
    assert!(offset_of!(Call, pledge) == 48 && offset_of!(Call, wire_limit) == 56);
    assert!(offset_of!(Call, plain_limit) == 64 && offset_of!(Call, work_left) == 72);
    assert!(offset_of!(Call, op) == 80 && offset_of!(Call, reserved) == 84);
    assert!(offset_of!(Reply, session) == 0 && offset_of!(Reply, consumed) == 8);
    assert!(offset_of!(Reply, produced) == 16 && offset_of!(Reply, size) == 24);
    assert!(offset_of!(Reply, work_used) == 32 && offset_of!(Reply, status) == 40);
    assert!(offset_of!(Reply, detail) == 44);
    assert!(STATE == 0 && STATUS == 8 && STACK_LIMIT == 24);
    assert!(WINDOW == 16);
};

pub const WINDOW: u64 = crate::abi_layout::CONTEXT_STEPS as u64;
pub const RESERVE: u64 = 32;
pub const TOKEN: u64 = 40;
pub const CURRENT: u64 = 48;
pub const INPUT: u64 = 56;
pub const OUTPUT: u64 = 64;
pub const OPENING: u64 = 72;
pub const FRAME_BYTES: u64 = 80;

pub const CLOSE: i64 = 5;
pub const CLOSED: i64 = 5;
pub const CAPACITY: i64 = 28;
pub const WORK_LIMIT: i64 = 29;
pub const CONTRACT: i64 = 31;
pub const FAULT: i64 = 32;

// The first allocation stays at one address until Close. Its prefix
// records the owner and self, then the root payer and the live backings.
// A payer is (available, parent). Inner payers live in the checked frame
// of their opening scope, never in the provider.
pub const OWNER: u64 = 0;
pub const SELF: u64 = 8;
pub const ROOT: u64 = 16;
pub const PARENT: u64 = 8;
pub const BACKINGS: u64 = 32;
pub const PHYSICAL: u64 = 8;
pub const CHARGE: u64 = 16;
pub const PAYER: u64 = 24;
pub const STRIDE: u64 = 32;
// The fixed host ledger has 64 slots including the session itself.
pub const SESSION: u64 = BACKINGS + 63 * STRIDE;

/// Only owned buffers and in-place data may outlive a call. Checking the
/// drop edges alone would miss views, which have no destructor.
pub fn owns_storage(shapes: &[crate::Row], codec: crate::TypeRef) -> bool {
    use crate::{Body, FieldTy};
    let mut pending = vec![codec];
    let mut seen = vec![false; shapes.len()];
    while let Some(t) = pending.pop() {
        let Some(row) = shapes.get(t.index()) else {
            return false;
        };
        if std::mem::replace(&mut seen[t.index()], true) {
            continue;
        }
        if row.finalizer.is_some() || row.held.is_some() {
            return false;
        }
        let mut owned = |field: &crate::Field| {
            let mut ty = &field.ty;
            while let FieldTy::Seq(item) | FieldTy::Array(item, _) = ty {
                ty = item;
            }
            match ty {
                FieldTy::Scalar(_) | FieldTy::Vector(_) => true,
                FieldTy::Inline(t) => {
                    pending.push(*t);
                    true
                }
                _ => false,
            }
        };
        let ok = match &row.body {
            Body::Record(fields) => fields.iter().all(&mut owned),
            Body::Variant(cases) => cases.iter().all(|case| case.fields.iter().all(&mut owned)),
        };
        if !ok {
            return false;
        }
    }
    true
}
