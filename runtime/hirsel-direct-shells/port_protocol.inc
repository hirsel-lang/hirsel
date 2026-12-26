@private_kernel
fn request_waiting() -> u8 noalloc {
    1u8
}

@private_kernel
fn request_shared() -> u8 noalloc {
    2u8
}

@private_kernel
fn request_notice() -> u8 noalloc {
    3u8
}

@private_kernel
fn request_withdrawn() -> u8 noalloc {
    4u8
}

@private_kernel
fn request_answered() -> u8 noalloc {
    5u8
}

@private_kernel
fn payload_bytes() -> u8 noalloc {
    0u8
}

@private_kernel
fn payload_indexed() -> u8 noalloc {
    1u8
}

@private_kernel
fn payload_numbered() -> u8 noalloc {
    2u8
}

@private_kernel
fn dst_none() -> u8 noalloc {
    0u8
}

@private_kernel
fn dst_bytes() -> u8 noalloc {
    1u8
}

@private_kernel
fn dst_packets() -> u8 noalloc {
    2u8
}

@private_kernel
fn dst_family() -> u8 noalloc {
    3u8
}

@private_kernel
fn dst_dir_slot() -> u8 noalloc {
    4u8
}

@private_kernel
fn dst_net_slot() -> u8 noalloc {
    5u8
}

@private_kernel
fn dst_exec_slot() -> u8 noalloc {
    6u8
}

@private_kernel
fn tls_receipt_bytes() -> u8 noalloc {
    10u8
}

@private_kernel
fn port_owned(lifecycle: u8) -> bool noalloc {
    lifecycle == request_notice() || lifecycle == request_withdrawn()
}

@private_kernel
fn stage_bytes(at: u64, buf: u64) noalloc {
    let row = rt.borrow_mut(RequestRow, at)
    row.payload_mode = payload_bytes()
    row.payload_fields = 1u8
    row.data = rt.load64(buf)
    row.length = rt.load64(buf + 8)
}

@private_kernel
fn indexed_mask(count: u64) -> u8 noalloc {
    rt.u8((1 << count) - 1)
}

@private_kernel
fn numbered_mask(count: u64) -> u8 noalloc {
    rt.u8((1 << (count + 1)) - 2)
}

// payload_fields is a mask of the public field numbers. A presenting client's
// fourth field follows the staging pointer and the offer count.
@private_kernel
fn stage_fields(at: u64, fields: u64, mode: u8, mask: u8) noalloc {
    let row = rt.borrow_mut(RequestRow, at)
    row.payload_mode = mode
    row.payload_fields = mask
    row.data = fields
}

@private_kernel
fn payload_slot(at: u64, field: u64) -> u64 noalloc {
    let row = rt.borrow(RequestRow, at)
    if row.payload_mode == payload_indexed()
        || (
            row.port_kind == 6u8
                && rt.load64(at + rt.offset_of(RequestRow, words)) == 30
                && field == 4
        ) {
        field
    } else {
        field - 1
    }
}

@private_kernel
fn stage_destination(at: u64, mode: u8, dst: u64, room: u64) noalloc {
    let row = rt.borrow_mut(RequestRow, at)
    row.dst_mode = mode
    row.dst = dst
    row.room = room
}

@private_kernel
fn stage_notice(at: u64, kind: u8, mode: u8, slot: u64) noalloc {
    let row = rt.borrow_mut(RequestRow, at)
    row.port_kind = kind
    row.lifecycle = request_notice()
    stage_destination(at, mode, slot, 0)
}

@private_kernel
fn clear_port_slot(port: u64, dst: u64, width: u64, occupied: u64) noalloc {
    let table = rt.borrow_mut(SlotTable, port + rt.offset_of(SlottedPort, table))
    rt.zero(dst, width)
    table.occupied_bytes = table.occupied_bytes - width
    while table.extent_bytes >= width
        && rt.load64(table.slots + table.extent_bytes - width + occupied) == 0 {
        table.extent_bytes = table.extent_bytes - width
    }
}

// Poll and seal both retire a notice under the registry lock. Free the Net
// state only once the lock has been released.
@private_kernel
fn retire_notice(port: u64, at: u64) -> u64 noalloc {
    let row = rt.borrow_mut(RequestRow, at)
    let mut state = 0
    if row.dst_mode == dst_net_slot() {
        state = rt.borrow(NetPortSlot, row.dst).state
        clear_port_slot(port, row.dst, bytes[NetPortSlot], rt.offset_of(NetPortSlot, key))
    } else if row.dst_mode == dst_exec_slot() {
        clear_port_slot(port, row.dst, bytes[ExecPortSlot], rt.offset_of(ExecPortSlot, peer))
    } else if row.dst_mode == dst_dir_slot() {
        clear_port_slot(port, row.dst, bytes[DirHandle], rt.offset_of(DirHandle, peer))
    }
    row.dst_mode = dst_none()
    row.dst = 0
    state
}
