//! Native operations on immutable compact windows.
use crate::{Context, cause::Cause, causes};

/// # Safety
/// The layout walker has checked that the whole word fits in the live window.
#[inline]
pub(super) unsafe fn read_word(base: u64, off: u64, bytes: usize) -> u64 {
    let ptr = (base + off) as *const u8;
    // Packed words have neither alignment nor tail padding.
    unsafe {
        match bytes {
            1 => u64::from(ptr.read()),
            2 => u64::from(u16::from_le(ptr.cast::<u16>().read_unaligned())),
            4 => u64::from(u32::from_le(ptr.cast::<u32>().read_unaligned())),
            8 => u64::from_le(ptr.cast::<u64>().read_unaligned()),
            #[expect(clippy::unreachable, reason = "the layout fixes tag and offset widths")]
            _ => unreachable!("invalid compact word width"),
        }
    }
}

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
    let range = hirsel_core_layout::writer::clone::range(table, width, at, len, |off, n| unsafe {
        read_word(base, off, n)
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
    let read = |offset, n| unsafe { read_word(base, offset, n) };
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
    let Some(size) = size.filter(|_| !block.is_null()) else {
        unsafe { causes::record_capacity(&mut *context, allocated.capacity, site) };
        return 1;
    };
    let used = size as u64 - 16;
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
        hirsel_core_layout::writer::projection::range(table, width, at, len, |off, n| unsafe {
            read_word(base, off, n)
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
            |_, off, n| unsafe { read_word(base, off, n) },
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
        hirsel_core_layout::writer::element::step_range(
            table,
            width,
            at,
            len,
            cur,
            |off, n| unsafe { read_word(base, off, n) },
        )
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
            |off, n| unsafe { read_word(sbase, off, n) },
            |off, n| unsafe { read_word(obase, off, n) },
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

#[test]
fn link_projection_keeps_the_window_and_checks_the_packed_distance() {
    use hirsel_core_layout::{
        Body, Carried, Case, Field, FieldTy, Repr, Row, Shape, TypeRef, Width, compute,
        writer::projection,
    };
    let row = |name: &str, repr, body| {
        Row::new(Shape {
            name: name.into(),
            presentation: Default::default(),
            repr,
            carried: Carried::Address,
            body,
            finalizer: None,
            clone: None,
            codec: None,
            key_codec: None,
            grant: 0,
            send: false,
            held: None,
        })
    };
    let field = |ty| Field {
        name: "value".into(),
        ty,
    };
    for niche in [false, true] {
        let mut cases = vec![
            Case {
                name: "End".into(),
                fields: vec![],
            },
            Case {
                name: "More".into(),
                fields: vec![field(FieldTy::Link(TypeRef(0)))],
            },
        ];
        if !niche {
            cases.push(Case {
                name: "Missing".into(),
                fields: vec![],
            });
        }
        let rows = [
            row("Chain", Repr::Compact(Width::U16), Body::Variant(cases)),
            row(
                "View",
                Repr::Scoped,
                Body::Record(vec![field(FieldTy::Locator(Box::new(FieldTy::Inline(
                    TypeRef(0),
                ))))]),
            ),
        ];
        let recipes = compute(&rows).unwrap();
        let plan = projection::table(&rows, &recipes, TypeRef(1), TypeRef(1), 1, 0).unwrap();
        for width in Width::ALL {
            let w = width.bytes();
            let at = if niche { 2 * w + 1 } else { 2 };
            let pos = at + u64::from(!niche);
            for (tag, distance, cut, valid) in [
                (1, pos - 1, 0, true),
                (1, pos, 0, true),
                (0, pos, 0, niche),
                (1, pos, 1, false),
                (1, 0, 0, false),
                (1, pos + 1, 0, false),
                (1, pos + (1 << (8 * w - 1)), 0, false),
            ] {
                let mut ctx = crate::context::new(65536);
                causes::task_start(&mut ctx).unwrap();
                let budget = (ctx.available(), ctx.steps);
                let mut bytes = vec![0u8; at as usize];
                if !niche {
                    bytes.push(tag);
                }
                bytes.extend_from_slice(&distance.to_le_bytes()[..w as usize]);
                let source = [bytes.as_ptr() as u64, pos + w - cut, at, w];
                let mut out = [u64::MAX; 4];
                // SAFETY: the live packed window and its static plan are disjoint from the output.
                let status = unsafe {
                    hirsel_core_locator_field(
                        &mut ctx,
                        &mut out,
                        &source,
                        plan.as_ptr(),
                        plan.len(),
                        17,
                    )
                };
                assert_eq!(
                    status,
                    u8::from(!valid),
                    "{width:?} {niche} {tag} {distance} {cut}"
                );
                if valid {
                    assert_eq!(out, [source[0], source[1], pos - distance, w]);
                    assert!(ctx.causes.iter().next().is_none());
                    assert_eq!((ctx.available(), ctx.steps), budget);
                } else {
                    assert_eq!(out, [u64::MAX; 4]);
                    let cause = ctx.causes.iter().next().unwrap();
                    assert_eq!((cause.kind(), cause.site), (crate::cause::BOUNDS, 17));
                }
            }
        }
    }
}
