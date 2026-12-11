//! Region allocation for a clone of an immutable compact value.
use crate::{Context, cause::Cause, causes};

/// # Safety
/// The checked call supplies one live locator, its compiler-generated extent
/// table, a destination region slot, and a disjoint four-word output.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_clone_locator(
    context: *mut Context,
    dest: *mut [u64; 4],
    region: *mut *mut crate::region::Region,
    source: *const [u64; 4],
    table: *const u8,
    table_bytes: usize,
    site: u64,
) -> u8 {
    let ctx = unsafe { &mut *context };
    let [base, len, at, width] = unsafe { source.read() };
    let table = unsafe { std::slice::from_raw_parts(table, table_bytes) };
    let range = hirsel_core_layout::writer::clone::range(table, width, at, len, |off, n| {
        let mut word = [0; 8];
        // The layout walk checks every word against the source window.
        unsafe { std::ptr::copy_nonoverlapping((base + off) as *const u8, word.as_mut_ptr(), n) };
        u64::from_le_bytes(word)
    });
    let Some((start, bytes, offset)) = range else {
        unsafe { causes::record(ctx, Cause::new(crate::cause::BOUNDS, site)) };
        return 1;
    };
    let size = bytes.checked_add(16).and_then(|v| usize::try_from(v).ok());
    let charge = hirsel_core_layout::charge::round8(bytes);
    let allocation = unsafe {
        crate::abi::hirsel_core_region_slot_alloc(
            ctx,
            region,
            size.unwrap_or(usize::MAX),
            8,
            charge.unwrap_or(u64::MAX),
            size.is_none() || charge.is_none(),
        )
    };
    let block = allocation.pointer;
    if block.is_null() {
        unsafe { causes::record_capacity(ctx, allocation.capacity, site) };
        return 1;
    }
    // A successful admission is distinct from the source allocation. Publish
    // only after copying the entire encoding and writing the frozen header.
    unsafe {
        block.cast::<[u64; 2]>().write([bytes, width]);
        if bytes != 0 {
            std::ptr::copy_nonoverlapping(
                (base + start) as *const u8,
                block.add(16),
                bytes as usize,
            );
        }
        dest.write([block.add(16) as u64, bytes, offset, width]);
    }
    0
}

/// Make the offset table of a SeqIndex, charging its original MEM-24 size.
/// # Safety
/// The checked call supplies a source locator, a live region slot, the
/// compiler-generated table, and a disjoint destination locator.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_sequence_offsets(
    context: *mut Context,
    dest: *mut [u64; 4],
    region: *mut *mut crate::region::Region,
    source: *const [u64; 4],
    table: *const u8,
    table_bytes: usize,
    site: u64,
) -> u8 {
    use hirsel_core_layout::writer::extent::{OffsetSource, skip};
    let [base, len, at, width] = unsafe { source.read() };
    let table = unsafe { std::slice::from_raw_parts(table, table_bytes) };
    let bounds = || {
        unsafe { causes::record(&mut *context, Cause::new(crate::cause::BOUNDS, site)) };
        1
    };
    if base.checked_add(len).is_none() {
        return bounds();
    }
    let read = |offset, n| {
        let mut word = [0; 8];
        // The layout reader bounds every word against the source locator.
        unsafe {
            std::ptr::copy_nonoverlapping((base + offset) as *const u8, word.as_mut_ptr(), n)
        };
        u64::from_le_bytes(word)
    };
    let Some(plan) = OffsetSource::read(table, width, at, len, read) else {
        return bounds();
    };
    let size = plan.allocation_size().and_then(|n| usize::try_from(n).ok());
    let allocated = unsafe {
        crate::abi::hirsel_core_region_slot_alloc(
            context,
            region,
            size.unwrap_or(usize::MAX),
            8,
            size.map_or(u64::MAX, |n| n as u64),
            size.is_none(),
        )
    };
    let block = allocated.pointer;
    if block.is_null() {
        unsafe { causes::record_capacity(&mut *context, allocated.capacity, site) };
        return 1;
    }
    let used = size.unwrap() as u64 - 16;
    if plan.copy {
        unsafe {
            std::ptr::copy_nonoverlapping(
                (base + plan.first) as *const u8,
                block.add(24),
                (used - 8) as usize,
            )
        };
    } else {
        let mut cursor = plan.first;
        for i in 0..plan.count {
            if unsafe { (*context).execution_ended() } {
                crate::run_stop::leave_on_ended();
            }
            if !unsafe { crate::steps::take_many(context, 1, site) } {
                return 1;
            }
            let Some(next) = skip(table, width, cursor, plan.end, read) else {
                return bounds();
            };
            unsafe {
                block
                    .add(24 + i as usize * 8)
                    .cast::<u64>()
                    .write((cursor - plan.first).to_le())
            };
            cursor = next;
        }
        if cursor != plan.end {
            return bounds();
        }
    }
    unsafe {
        block.cast::<[u64; 3]>().write([used, 8, plan.count]);
        dest.write([block.add(16) as u64, used, 0, 8]);
    }
    0
}

/// # Safety
/// The checked call supplies disjoint descriptors and a constant projection
/// program compiled for their respective types.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_locator_field(
    context: *mut Context,
    dest: *mut [u64; 4],
    source: *const [u64; 4],
    table: *const u8,
    table_bytes: usize,
    site: u64,
) -> u8 {
    let [base, len, at, width] = unsafe { source.read() };
    let table = unsafe { std::slice::from_raw_parts(table, table_bytes) };
    let projected = base.checked_add(len).and_then(|_| {
        hirsel_core_layout::writer::projection::range(table, width, at, len, |off, n| {
            let mut word = [0; 8];
            unsafe {
                std::ptr::copy_nonoverlapping((base + off) as *const u8, word.as_mut_ptr(), n)
            };
            u64::from_le_bytes(word)
        })
    });
    let Some((offset, len, at)) = projected else {
        unsafe { causes::record(&mut *context, Cause::new(crate::cause::BOUNDS, site)) };
        return 1;
    };
    unsafe { dest.write([base + offset, len, at, width]) };
    0
}

/// # Safety
/// The caller supplies live, disjoint source/destination descriptors and a
/// static element plan matching their checked sequence and element types.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_locator_element(
    context: *mut Context,
    dest: *mut [u64; 4],
    source: *const [u64; 4],
    index: u64,
    table: *const u8,
    table_bytes: usize,
    site: u64,
) -> u8 {
    let [base, len, at, width] = unsafe { source.read() };
    let table = unsafe { std::slice::from_raw_parts(table, table_bytes) };
    let ctx = unsafe { &mut *context };
    let result = if base.checked_add(len).is_some() {
        hirsel_core_layout::writer::element::range(
            ctx,
            table,
            width,
            at,
            len,
            index,
            |_, off, n| {
                let mut word = [0; 8];
                unsafe {
                    std::ptr::copy_nonoverlapping((base + off) as *const u8, word.as_mut_ptr(), n)
                };
                u64::from_le_bytes(word)
            },
            |ctx| {
                if ctx.execution_ended() {
                    crate::run_stop::leave_on_ended();
                }
                if unsafe { crate::steps::take_many(ctx, 1, site) } {
                    Ok(())
                } else {
                    Err(())
                }
            },
        )
    } else {
        Ok(None)
    };
    match result {
        Ok(Some((delta, len, at))) => {
            unsafe { dest.write([base + delta, len, at, width]) };
            0
        }
        Err(()) => 1,
        Ok(None) => {
            unsafe { causes::record(ctx, Cause::new(crate::cause::BOUNDS, site)) };
            1
        }
    }
}

/// Consume a sealed descriptor. Its first four words are the immutable used
/// window. The private tail belongs to the allocation's original payer.
/// # Safety
/// The checked call supplies one live sealed builder by take, its region
/// witness, and disjoint, aligned space for the result.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_finish_builder(
    dest: *mut [u64; 4],
    builder: *const [u64; 8],
    region: *const *mut crate::region::Region,
    trim: u64,
) {
    let [base, len, at, width, _block, entry, previous, retained] = unsafe { builder.read() };
    if trim != 0 {
        unsafe {
            super::hirsel_core_region_lower_charge(*region, entry as usize, previous, retained)
        };
    }
    unsafe { dest.write([base, len, at, width]) };
}

/// # Safety
/// The checked call consumes a live `Mut(seq u8)` region buffer and writes a
/// disjoint 8-word sealed builder descriptor.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn hirsel_core_seal_builder(
    context: *mut Context,
    dest: *mut [u64; 8],
    source: *mut [u64; 3],
    root_at: u64,
    used: u64,
    width: u64,
    entry: u64,
    previous: u64,
    site: u64,
) -> u8 {
    let [block, cap_len, _cap] = unsafe { source.read() };
    let bounds = || {
        unsafe { causes::record(&mut *context, Cause::new(crate::cause::BOUNDS, site)) };
        1
    };
    if !matches!(width, 2 | 4 | 8)
        || block == 0
        || cap_len < 16
        || used > cap_len - 16
        || root_at > used
    {
        return bounds();
    }
    let Some(retained) = hirsel_core_layout::charge::round8(used) else {
        return bounds();
    };
    unsafe {
        source.write([0, 0, 0]);
        dest.write([
            block + 16,
            used,
            root_at,
            width,
            block,
            entry,
            previous,
            retained,
        ]);
    }
    0
}

/// # Safety
/// The checked call consumes a non-empty `SpanBuilder` region buffer and writes
/// a disjoint 4-word `FixedSpan` locator.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_freeze_span(
    context: *mut Context,
    dest: *mut [u64; 4],
    source: *mut [u64; 3],
    site: u64,
) -> u8 {
    let [block, len, _cap] = unsafe { source.read() };
    if block == 0 || len < 24 {
        unsafe { causes::record(&mut *context, Cause::new(crate::cause::BOUNDS, site)) };
        return 1;
    }
    unsafe {
        source.write([0, 0, 0]);
        dest.write([block + 16, len - 16, 0, 8]);
    }
    0
}

/// # Safety
/// The checked call supplies a live sequence locator, a mutable cursor word,
/// a static element plan, and a disjoint destination locator.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_locator_step(
    context: *mut Context,
    dest: *mut [u64; 4],
    source: *const [u64; 4],
    cursor: *mut u64,
    table: *const u8,
    table_bytes: usize,
    site: u64,
) -> u8 {
    let [base, len, at, width] = unsafe { source.read() };
    let cur = unsafe { cursor.read() };
    let table = unsafe { std::slice::from_raw_parts(table, table_bytes) };
    let stepped = base.checked_add(len).and_then(|_| {
        hirsel_core_layout::writer::element::step_range(table, width, at, len, cur, |off, n| {
            let mut word = [0; 8];
            unsafe {
                std::ptr::copy_nonoverlapping((base + off) as *const u8, word.as_mut_ptr(), n)
            };
            u64::from_le_bytes(word)
        })
    });
    let Some((delta, out_len, out_at, next)) = stepped else {
        unsafe { causes::record(&mut *context, Cause::new(crate::cause::BOUNDS, site)) };
        return 1;
    };
    unsafe {
        cursor.write(next);
        dest.write([base + delta, out_len, out_at, width]);
    }
    0
}

/// # Safety
/// The checked call supplies a live `SeqIndex` pair, an index, a static element
/// plan, and a disjoint destination locator.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_seq_index_element(
    context: *mut Context,
    dest: *mut [u64; 4],
    source: *const [u64; 8],
    index: u64,
    table: *const u8,
    table_bytes: usize,
    site: u64,
) -> u8 {
    let [sbase, slen, sat, sw, obase, olen, oat, ow] = unsafe { source.read() };
    let table = unsafe { std::slice::from_raw_parts(table, table_bytes) };
    let selected = if sbase.checked_add(slen).is_some() && obase.checked_add(olen).is_some() {
        hirsel_core_layout::writer::element::seq_index_range(
            table,
            sw,
            sat,
            slen,
            ow,
            oat,
            olen,
            index,
            |off, n| {
                let mut word = [0; 8];
                unsafe {
                    std::ptr::copy_nonoverlapping((sbase + off) as *const u8, word.as_mut_ptr(), n)
                };
                u64::from_le_bytes(word)
            },
            |off, n| {
                let mut word = [0; 8];
                unsafe {
                    std::ptr::copy_nonoverlapping((obase + off) as *const u8, word.as_mut_ptr(), n)
                };
                u64::from_le_bytes(word)
            },
        )
    } else {
        None
    };
    let Some((delta, out_len, out_at)) = selected else {
        unsafe { causes::record(&mut *context, Cause::new(crate::cause::BOUNDS, site)) };
        return 1;
    };
    unsafe { dest.write([sbase + delta, out_len, out_at, sw]) };
    0
}
