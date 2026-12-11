//! Native entries for checked compact record/variant and plain streaming writers.
use super::{BOUNDS, Context, Reservation, SequenceFrame, WriteRoot, append::Callback, bounds};
use hirsel_core_layout::writer::{OVERFLOW, ReceiptError, encode::RecordPlan};
use std::{mem::MaybeUninit, ptr};

/// # Safety
/// The checked call supplies a live compact variant frame, disjoint fit output,
/// and the compiler-generated record plan.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_writer_case(
    ctx: *mut Context,
    writer: *mut SequenceFrame,
    fit: *mut u8,
    plan_word: u64,
    site: u64,
) -> u8 {
    let plan = RecordPlan::decode(plan_word);
    let frame = unsafe { &mut *writer };
    let root = unsafe { &mut *(frame.root as *mut WriteRoot) };
    match frame.select_case(
        writer as u64,
        root,
        plan.case,
        plan.tag_width,
        |at, n, bits| unsafe {
            ptr::copy_nonoverlapping(bits.to_le_bytes().as_ptr(), at as *mut u8, n);
        },
    ) {
        Reservation::Fits(_) => {
            unsafe { fit.write(1) };
            0
        }
        Reservation::Overflow => {
            unsafe { fit.write(0) };
            0
        }
        Reservation::Bounds => unsafe { bounds(ctx, site) },
    }
}

/// # Safety
/// The checked call supplies the live parent record/variant frame, region token,
/// scoped child callback closure, disjoint fit byte, and compiler-generated plans.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn hirsel_core_writer_field(
    ctx: *mut Context,
    parent: *mut SequenceFrame,
    region: *mut u8,
    closure: *const u64,
    fit: *mut u8,
    record_plan: u64,
    field: u64,
    cb_plan: u64,
    site: u64,
) -> u8 {
    let rec = RecordPlan::decode(record_plan);
    let root = unsafe { (*parent).root } as *mut WriteRoot;
    let mut slot = MaybeUninit::<SequenceFrame>::uninit();
    let child = slot.as_mut_ptr();
    let opened = unsafe {
        (*parent).begin_field(
            parent as u64,
            child as u64,
            &mut *root,
            rec.is_variant,
            rec.case,
            field,
            cb_plan & 255,
        )
    };
    let failed = |error| match error {
        ReceiptError::Bounds => unsafe { bounds(ctx, site) },
        ReceiptError::Overflow => {
            unsafe { fit.write(0) };
            0
        }
    };
    match opened {
        Ok(frame) => unsafe { child.write(frame) },
        Err(error) => return failed(error),
    }
    let poison = || unsafe {
        if (*root).failure == 0 {
            (*root).failure = BOUNDS;
        }
        (*root).active = 0;
    };
    if unsafe { (*ctx).execution_ended() } {
        crate::run_stop::leave_on_ended();
    }
    if !unsafe { crate::steps::take_many(ctx, 1, site) } {
        poison();
        return 1;
    }
    let code: Callback = unsafe { std::mem::transmute(closure.read()) };
    let env = unsafe { closure.add(1).read() } as *mut u8;
    let mut result = [0u64; 4];
    let dest = result.as_mut_ptr().cast::<u8>();
    let status = unsafe { code(ctx, dest, env, child, region, site) };
    if status != 0 {
        poison();
        return status;
    }
    let tag = unsafe { dest.add(((cb_plan >> 8) & 255) as usize).read() };
    if tag == 1 {
        unsafe {
            if (*root).failure == BOUNDS {
                return bounds(ctx, site);
            }
            (*root).failure = OVERFLOW;
            (*root).active = 0;
            fit.write(0);
        }
        return 0;
    }
    if tag != 0 {
        poison();
        return unsafe { bounds(ctx, site) };
    }
    let words = unsafe {
        dest.add((cb_plan >> 16) as usize)
            .cast::<u64>()
            .cast_const()
    };
    let receipt = unsafe { [words.read_unaligned(), words.add(1).read_unaligned()] };
    match unsafe {
        (*parent).receive_field(
            parent as u64,
            &*child,
            &mut *root,
            rec.is_variant,
            rec.case,
            field,
            receipt,
        )
    } {
        Ok(()) => {
            unsafe { fit.write(1) };
            0
        }
        Err(error) => failed(error),
    }
}

/// # Safety
/// The checked call supplies a live compact frame, readable scalar input,
/// disjoint fit byte, and compiler-generated plan constants.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn hirsel_core_writer_field_scalar(
    ctx: *mut Context,
    writer: *mut SequenceFrame,
    source: *const u8,
    fit: *mut u8,
    record_plan: u64,
    field: u64,
    code: u64,
    site: u64,
) -> u8 {
    let rec = RecordPlan::decode(record_plan);
    let frame = unsafe { &mut *writer };
    let root = unsafe { &mut *(frame.root as *mut WriteRoot) };
    let Some(scalar) = hirsel_core_layout::writer::leaf_scalar(code) else {
        root.failure = BOUNDS;
        return unsafe { bounds(ctx, site) };
    };
    match frame.check_field(writer as u64, root, rec.is_variant, rec.case, field) {
        Reservation::Fits(_) => {}
        Reservation::Overflow => {
            unsafe { fit.write(0) };
            return 0;
        }
        Reservation::Bounds => return unsafe { bounds(ctx, site) },
    }
    let size = scalar.size();
    let mut bytes = [0u8; 8];
    unsafe { ptr::copy_nonoverlapping(source, bytes.as_mut_ptr(), size as usize) };
    let bits = u64::from_le_bytes(bytes);
    match root.reserve(writer as u64, size) {
        Reservation::Fits(at) => {
            if !scalar.valid_bits(bits) {
                root.failure = BOUNDS;
                return unsafe { bounds(ctx, site) };
            }
            unsafe {
                ptr::copy_nonoverlapping(bits.to_le_bytes().as_ptr(), at as *mut u8, size as usize);
                fit.write(1);
            }
            frame.advance_field();
            0
        }
        Reservation::Overflow => {
            unsafe { fit.write(0) };
            0
        }
        Reservation::Bounds => unsafe { bounds(ctx, site) },
    }
}

fn run_value_table(table: &[u8], writer: u64, root: &mut WriteRoot, source: u64) -> Reservation {
    hirsel_core_layout::writer::encode::emit_value(
        table,
        writer,
        root,
        source,
        &|addr, n| {
            let mut bytes = [0u8; 8];
            unsafe { ptr::copy_nonoverlapping(addr as *const u8, bytes.as_mut_ptr(), n) };
            u64::from_le_bytes(bytes)
        },
        &|addr, n| unsafe { std::slice::from_raw_parts(addr as *const u8, n).to_vec() },
        &mut |addr, n, bits| unsafe {
            ptr::copy_nonoverlapping(bits.to_le_bytes().as_ptr(), addr as *mut u8, n)
        },
        &mut |dst, src, n| unsafe { ptr::copy_nonoverlapping(src as *const u8, dst as *mut u8, n) },
    )
}

/// # Safety
/// The checked call supplies a live compact frame, readable input place,
/// disjoint fit byte, and compiler-generated value encoding table.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn hirsel_core_writer_field_value(
    ctx: *mut Context,
    writer: *mut SequenceFrame,
    source: *const u8,
    fit: *mut u8,
    record_plan: u64,
    field: u64,
    table: *const u8,
    table_len: usize,
    site: u64,
) -> u8 {
    let rec = RecordPlan::decode(record_plan);
    let frame = unsafe { &mut *writer };
    let root = unsafe { &mut *(frame.root as *mut WriteRoot) };
    let table = unsafe { std::slice::from_raw_parts(table, table_len) };
    match frame.check_field(writer as u64, root, rec.is_variant, rec.case, field) {
        Reservation::Fits(_) => {}
        Reservation::Overflow => {
            unsafe { fit.write(0) };
            return 0;
        }
        Reservation::Bounds => return unsafe { bounds(ctx, site) },
    }
    match run_value_table(table, writer as u64, root, source as u64) {
        Reservation::Fits(_) => {
            frame.advance_field();
            unsafe { fit.write(1) };
            0
        }
        Reservation::Overflow => {
            unsafe { fit.write(0) };
            0
        }
        Reservation::Bounds => unsafe { bounds(ctx, site) },
    }
}

/// # Safety
/// The checked call consumes a non-scalar plain or `FixedSpan` frame, reads
/// the checked input place, and writes three disjoint receipt outputs.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn hirsel_core_writer_emit_plain(
    ctx: *mut Context,
    writer: *mut SequenceFrame,
    source: *const u8,
    fit: *mut u8,
    id: *mut u64,
    offset: *mut u64,
    table: *const u8,
    table_len: usize,
    site: u64,
) -> u8 {
    let frame = unsafe { &mut *writer };
    let root = unsafe { &mut *(frame.root as *mut WriteRoot) };
    let table = unsafe { std::slice::from_raw_parts(table, table_len) };
    if frame.finished != 0 || frame.start != root.used {
        root.failure = BOUNDS;
        return unsafe { bounds(ctx, site) };
    }
    let result = match run_value_table(table, writer as u64, root, source as u64) {
        Reservation::Fits(_) => frame.finish_plain(writer as u64, root),
        other => other,
    };
    let receipt = match result {
        Reservation::Fits(start) => (1, root.build_id, start),
        Reservation::Overflow => (0, 0, 0),
        Reservation::Bounds => return unsafe { bounds(ctx, site) },
    };
    unsafe {
        fit.write(receipt.0);
        id.write(receipt.1);
        offset.write(receipt.2);
    }
    0
}

/// # Safety
/// The checked call consumes a completed compact record/variant frame and
/// writes three disjoint receipt outputs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_writer_finish_record(
    ctx: *mut Context,
    writer: *mut SequenceFrame,
    fit: *mut u8,
    id: *mut u64,
    offset: *mut u64,
    plan_word: u64,
    site: u64,
) -> u8 {
    let plan = RecordPlan::decode(plan_word);
    let frame = unsafe { &mut *writer };
    let root = unsafe { &mut *(frame.root as *mut WriteRoot) };
    let receipt =
        match frame.finish_record(writer as u64, root, plan.is_variant, plan.case, plan.fields) {
            Reservation::Fits(start) => (1, root.build_id, start),
            Reservation::Overflow => (0, 0, 0),
            Reservation::Bounds => return unsafe { bounds(ctx, site) },
        };
    unsafe {
        fit.write(receipt.0);
        id.write(receipt.1);
        offset.write(receipt.2);
    }
    0
}
