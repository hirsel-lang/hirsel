//! Rebuild or drop an item in the destination unit.
use super::*;
use crate::unit::packing::{hirsel_core_media_drop, hirsel_core_socket_drop, seq_charge};
use hirsel_core_layout::abi_layout;
pub(super) fn check_recording(_owners: &[[u64; 4]]) {
    #[cfg(feature = "record")]
    if let Some(group) = tasks::running::current_group()
        && _owners.iter().any(|o| o[1] == RESOURCE)
    {
        if group.replaying() {
            crate::recording::units::replay::refuse_take(Some(group), "a resource crossing");
        }
        stop_static(b"RecordingUnsupported");
    }
}

/// # Safety
/// The sender exclusively owns the live rows until publication.
pub(super) unsafe fn cross_resources(unit: &mut LangUnit, value: *const u8, owners: &[[u64; 4]]) {
    for &[at, kind, storage, grant] in owners {
        if kind != RESOURCE {
            continue;
        }
        if grant != 0 {
            stop_static(b"UnitLedger");
        }
        let bytes = charge::resource(storage, grant).unwrap_or_else(|| stop_static(b"UnitLedger"));
        // SAFETY: this live holder owns a resource with mechanical cleanup only.
        unsafe {
            let p = ptr::NonNull::new_unchecked(word(value.add(at as usize)) as *mut u8);
            if let Some(charge) = causes::cross_resource(p, bytes) {
                unit.charges().track_resource(charge);
            }
        }
    }
}

/// Free the seq buffers of a value whose content has been copied out; its
/// clients have moved and are not touched. `context` is the running task's
/// when the caller has it.
/// # Safety
/// `value` holds an item laid out as `owners` describe that owns each nonempty sequence buffer,
/// charged at its capacity. Those buffers are not used again.
pub(crate) unsafe fn free_owners(context: Option<&Context>, value: *const u8, owners: &[[u64; 4]]) {
    // SAFETY: the value owns each nonempty buffer, charged at its capacity.
    unsafe {
        for o in owners {
            if o[1] == SEQ {
                let at = value.add(o[0] as usize);
                let cap = word(at.add(16));
                if cap != 0 {
                    let p = word(at) as *mut u8;
                    block::free_with(ptr::NonNull::new_unchecked(p), round8(cap * o[3]), context);
                }
            }
        }
    }
}

/// Rebuild an item from `data` into `dest`: each seq gets a fresh buffer at
/// length capacity from `payer`, whose charge was admitted by the caller.
/// # Safety
/// `context` is the running task's. `data` was packed for the layout `bytes` and `owners` describe,
/// `dest` is writable for `bytes`, and the owners' charge to `payer` was admitted.
pub unsafe fn unpack(
    context: *mut Context,
    payer: crate::funding::Payer,
    data: &[u8],
    sockets: Option<&CrossingSockets>,
    dest: *mut u8,
    bytes: u64,
    owners: &[[u64; 4]],
) {
    // SAFETY: `data` was packed for the same layout and `dest` is writable.
    unsafe {
        let owners = &*live_rows(data.as_ptr(), owners);
        ptr::copy_nonoverlapping(data.as_ptr(), dest, bytes as usize);
        attach_sockets(context, dest, socket_offsets(owners), sockets);
        unpack_owners(
            context,
            payer,
            data.as_ptr().add(bytes as usize),
            dest,
            owners,
        );
    }
}

/// Rebuild the sequence owners after the item's flat bytes have been copied.
/// # Safety
/// `context` is the running task's. `dest` holds the item's flat bytes and `content` its packed
/// sequence content, laid out as `owners` describe, and the owners' charge to `payer` was admitted.
pub(crate) unsafe fn unpack_owners(
    context: *mut Context,
    payer: crate::funding::Payer,
    content: *const u8,
    dest: *mut u8,
    owners: &[[u64; 4]],
) {
    // SAFETY: the receiver admitted the owners and the flat bytes give their lengths.
    unsafe {
        let mut at = 0;
        for o in owners {
            if o[1] != SEQ {
                continue;
            }
            let slot = dest.add(o[0] as usize);
            let len = word(slot.add(8));
            let n = (len * o[2]) as usize;
            if len == 0 {
                set_word(slot, 0);
                set_word(slot.add(16), 0);
                continue;
            }
            let p = block::allocate_guest(
                &*context,
                payer,
                seq_charge(len, o[3]),
                n,
                o[2].clamp(1, 16) as usize,
                abi_layout::NATIVE_PLAIN,
            );
            ptr::copy_nonoverlapping(content.add(at), p.as_ptr(), n);
            at += n;
            set_word(slot, p.as_ptr() as u64);
            set_word(slot.add(16), len);
        }
    }
}

/// Drop the moved owners of an item that no one received.
/// # Safety
/// `context` is the running task's in `unit`. `flat` holds the item as it was packed, laid out as
/// `owners` describe, and the item owns `sockets`.
pub(crate) unsafe fn drop_packed_owners(
    context: *mut Context,
    unit: &mut LangUnit,
    flat: *const u8,
    owners: &[[u64; 4]],
    sockets: Option<&CrossingSockets>,
) {
    // SAFETY: the flat bytes hold the item as it was packed.
    let owners = &*unsafe { live_rows(flat, owners) };
    if let Some(sockets) = sockets {
        let keys = sockets.discard();
        for key in keys {
            // SAFETY: the item owned this socket in the current unit.
            unsafe { hirsel_core_socket_drop(context, key) };
        }
    }
    for o in owners {
        if o[1] == CLIENT {
            // SAFETY: the item holds this inline handle and owns the client.
            let h = unsafe { word(flat.add(o[0] as usize)) } as *mut ClientH;
            if !h.is_null() {
                unit.drop_client(unsafe { ClientH::take(h) });
            }
        } else if o[1] == RESOURCE {
            // SAFETY: the packed holder owns this block and has no field cleanup.
            unsafe {
                let p = ptr::NonNull::new_unchecked(word(flat.add(o[0] as usize)) as *mut u8);
                causes::resource_free_with(p, o[2], context.as_ref());
            }
        } else if o[1] == MEDIA {
            // SAFETY: the packed item still owns the live media word.
            unsafe {
                hirsel_core_media_drop(context, word(flat.add(o[0] as usize)));
            }
        } else if o[1] == SHARED {
            // SAFETY: the item moved this holder here and no one received it.
            unsafe {
                crate::shared::release(unit, context, word(flat.add(o[0] as usize)) as *mut u8)
            };
        } else if o[1] == POSTED_PUBLISHER || o[1] == POSTED_READER {
            // SAFETY: the item moved this Posted handle here and no one received it.
            let root = unsafe { word(flat.add(o[0] as usize)) } as *mut crate::posted::PostedRoot;
            if !root.is_null() {
                unsafe { crate::posted::drop_handle_in_unit(unit, context, root) };
            }
        }
    }
}
