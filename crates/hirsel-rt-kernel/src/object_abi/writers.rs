//! Native entries for closed stream writer operations.
mod append;
mod build;
mod record;
use crate::{Context, cause::Cause, causes};
pub use append::hirsel_core_writer_append;
pub use build::hirsel_core_build_stream;
use hirsel_core_layout::writer::{BOUNDS, Reservation, SequenceFrame, WriteRoot};
pub use record::{
    hirsel_core_writer_case, hirsel_core_writer_emit_plain, hirsel_core_writer_field,
    hirsel_core_writer_field_scalar, hirsel_core_writer_field_value,
    hirsel_core_writer_finish_record,
};
use std::ptr;

/// # Safety
/// All writer frames begin with their private root pointer. Its block and the
/// scoped input loan remain live throughout this operation.
unsafe fn append_text(
    ctx: *mut Context,
    frame: *const SequenceFrame,
    source: Option<(*const u8, usize)>,
    fit: *mut u8,
    site: u64,
) -> u8 {
    // SAFETY: the checked Text writer is an engine-created invocation.
    let root = unsafe { &mut *((*frame).root as *mut WriteRoot) };
    let len = source.map_or(0, |(_, len)| len);
    match root.reserve(frame as u64, len as u64) {
        Reservation::Fits(at) => {
            if let Some((data, len)) = source {
                // A zero-length sequence can have a null data word.
                if len == 0 {
                    unsafe { fit.write(1) };
                    return 0;
                }
                let bytes = unsafe { std::slice::from_raw_parts(data, len) };
                if std::str::from_utf8(bytes).is_ok() {
                    // A published input in this block ends before the reservation.
                    unsafe {
                        ptr::copy_nonoverlapping(data, at as *mut u8, len);
                        fit.write(1);
                    }
                    return 0;
                }
            }
            root.failure = BOUNDS;
        }
        Reservation::Overflow => {
            unsafe { fit.write(0) };
            return 0;
        }
        Reservation::Bounds => {}
    }
    unsafe { causes::record(&mut *ctx, Cause::new(crate::cause::BOUNDS, site)) };
    1
}

/// # Safety
/// The checked call supplies the live context, engine frame, readable byte
/// carrier and a disjoint output byte for the reservation result.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_writer_push(
    ctx: *mut Context,
    frame: *const SequenceFrame,
    source: *const u64,
    fit: *mut u8,
    site: u64,
) -> u8 {
    let source = unsafe { (source.read() as *const u8, source.add(1).read() as usize) };
    unsafe { append_text(ctx, frame, Some(source), fit, site) }
}

/// # Safety
/// The context, frame and fit byte satisfy the same contract as writer_push.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_writer_scalar(
    ctx: *mut Context,
    frame: *const SequenceFrame,
    c: u32,
    fit: *mut u8,
    site: u64,
) -> u8 {
    let mut buffer = [0; 4];
    let encoded = char::from_u32(c).map(|c| {
        let bytes = c.encode_utf8(&mut buffer);
        (bytes.as_ptr(), bytes.len())
    });
    unsafe { append_text(ctx, frame, encoded, fit, site) }
}

/// Finalize the active Text invocation and return its public receipt bits.
/// # Safety
/// The checked call supplies an engine-created Text frame and disjoint output
/// slots. The frame and its private root are live throughout the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_writer_close_text(
    ctx: *mut Context,
    frame: *mut SequenceFrame,
    fit: *mut u8,
    id: *mut u64,
    offset: *mut u64,
    site: u64,
) -> u8 {
    // SAFETY: the writer's mutable authority covers its frame and private root.
    let address = frame as u64;
    let frame = unsafe { &mut *frame };
    let root = unsafe { &mut *(frame.root as *mut WriteRoot) };
    let receipt = match frame.finish_text(address, root) {
        Reservation::Fits(count) => {
            // SAFETY: finish checked that the reserved header fits the admitted
            // block and that its byte count is representable at the root width.
            unsafe {
                ptr::copy_nonoverlapping(
                    count.to_le_bytes().as_ptr(),
                    (root.data + frame.start) as *mut u8,
                    root.width as usize,
                );
            }
            (1, root.build_id, frame.start)
        }
        Reservation::Overflow => (0, 0, 0),
        Reservation::Bounds => {
            unsafe { causes::record(&mut *ctx, Cause::new(crate::cause::BOUNDS, site)) };
            return 1;
        }
    };
    unsafe {
        fit.write(receipt.0);
        id.write(receipt.1);
        offset.write(receipt.2);
    }
    0
}

/// Consume a scalar writer, preserving the operand's exact wire bits.
/// # Safety
/// The checked call supplies its private frame, a readable scalar and three
/// disjoint receipt outputs. The compiler selects the scalar encoding.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_writer_emit_leaf(
    ctx: *mut Context,
    writer: *mut SequenceFrame,
    source: *const u8,
    fit: *mut u8,
    id: *mut u64,
    offset: *mut u64,
    code: u64,
    site: u64,
) -> u8 {
    let frame = unsafe { &mut *writer };
    let root = unsafe { &mut *(frame.root as *mut WriteRoot) };
    let Some(scalar) = hirsel_core_layout::writer::leaf_scalar(code) else {
        root.failure = BOUNDS;
        return unsafe { bounds(ctx, site) };
    };
    let mut bytes = [0; 8];
    unsafe { ptr::copy_nonoverlapping(source, bytes.as_mut_ptr(), scalar.size() as usize) };
    let result = frame.emit_leaf(
        writer as u64,
        root,
        scalar,
        u64::from_le_bytes(bytes),
        |at, len, bits| unsafe {
            ptr::copy_nonoverlapping(bits.to_le_bytes().as_ptr(), at as *mut u8, len)
        },
    );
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

/// Seal a receipted sequence. Trailer entries and header destinations are private.
/// # Safety
/// The caller supplies its active sequence frame, three disjoint result places,
/// and the immutable extent table generated for this frame's element type.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_writer_close_sequence(
    context: *mut Context,
    writer: *mut SequenceFrame,
    fit: *mut u8,
    id: *mut u64,
    offset: *mut u64,
    table: *const u8,
    len: usize,
    site: u64,
) -> u8 {
    let frame = unsafe { &mut *writer };
    let root = unsafe { &mut *(frame.root as *mut WriteRoot) };
    let table = unsafe { std::slice::from_raw_parts(table, len) };
    let (data, width) = (root.data, root.width);
    let seq = frame.sequence;
    let put = |at, word: u64| unsafe {
        ptr::copy_nonoverlapping(
            word.to_le_bytes().as_ptr(),
            (data + at) as *mut u8,
            width as usize,
        )
    };
    let result = frame.finish_sequence(
        writer as u64,
        root,
        table != u64::MAX.to_le_bytes(),
        |slot, at| {
            if unsafe { (*context).execution_ended() } {
                crate::run_stop::leave_on_ended();
            }
            if !unsafe { crate::steps::take_many(context, 1, site) } {
                return Err(1);
            }
            let next =
                hirsel_core_layout::writer::extent::skip(table, width, at, seq.end, |off, n| {
                    let mut word = [0; 8];
                    unsafe {
                        ptr::copy_nonoverlapping((data + off) as *const u8, word.as_mut_ptr(), n)
                    };
                    u64::from_le_bytes(word)
                });
            if next.is_some() {
                put(slot, at - seq.first);
            }
            Ok(next)
        },
    );
    let receipt = match result {
        Ok(Reservation::Fits(length)) => {
            put(frame.start, seq.count);
            put(frame.start + width, length);
            (1, root.build_id, frame.start)
        }
        Ok(Reservation::Overflow) => (0, 0, 0),
        Ok(Reservation::Bounds) => return unsafe { bounds(context, site) },
        Err(status) => return status,
    };
    unsafe {
        fit.write(receipt.0);
        id.write(receipt.1);
        offset.write(receipt.2);
    }
    0
}

unsafe fn bounds(context: *mut Context, site: u64) -> u8 {
    // SAFETY: the calling operation holds the running task context.
    unsafe { causes::record(&mut *context, Cause::new(crate::cause::BOUNDS, site)) };
    1
}

/// Walk only the committed children of the active sequence. The extent table
/// is generated from the checked result payload and embedded by the engine.
/// # Safety
/// All pointers name live engine storage, the table is a read-only constant,
/// and the destination has room for five aligned native words.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_writer_completed(
    context: *mut Context,
    dest: *mut [u64; 5],
    writer: *const SequenceFrame,
    index: u64,
    table: *const u8,
    len: usize,
    site: u64,
) -> u8 {
    let frame = unsafe { &*writer };
    let root = unsafe { &*(frame.root as *const WriteRoot) };
    let table = unsafe { std::slice::from_raw_parts(table, len) };
    let bounds = || unsafe { bounds(context, site) };
    if !frame.active(writer as u64, root) {
        return bounds();
    }
    let seq = frame.sequence;
    if seq.first > seq.end
        || seq.end > root.used
        || root.used > root.capacity
        || root.data.checked_add(seq.end).is_none()
    {
        return bounds();
    }
    let result = seq.completed(
        index,
        || {
            // A lookup is pure. Honor the embedding deadline and step budget at
            // each predecessor without delivering a task cancellation here.
            if unsafe { (*context).execution_ended() } {
                crate::run_stop::leave_on_ended();
            }
            if unsafe { crate::steps::take_many(context, 1, site) } {
                Ok(())
            } else {
                Err(1)
            }
        },
        |at| {
            hirsel_core_layout::writer::extent::skip(table, root.width, at, seq.end, |off, n| {
                let mut word = [0; 8];
                // The extent reader checks the width and complete span before reading a word.
                unsafe {
                    ptr::copy_nonoverlapping((root.data + off) as *const u8, word.as_mut_ptr(), n)
                };
                u64::from_le_bytes(word)
            })
            .ok_or_else(bounds)
        },
    );
    let range = match result {
        Ok(range) => range,
        Err(status) => return status,
    };
    let Some(words) = frame.option(range, root) else {
        return bounds();
    };
    unsafe { dest.write(words) };
    0
}

/// Read one receipted scalar or packed record without exposing its writer.
/// # Safety
/// The checked call supplies the active sequence frame and a disjoint mutable
/// destination for the three-word read-only byte carrier.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_writer_plain(
    context: *mut Context,
    dest: *mut [u64; 3],
    writer: *const SequenceFrame,
    index: u64,
    last: u64,
    stride: u64,
    site: u64,
) -> u8 {
    let frame = unsafe { &*writer };
    let root = unsafe { &*(frame.root as *const WriteRoot) };
    match frame.plain_window(
        writer as u64,
        root,
        (last == 0).then_some(index),
        stride,
        || {
            if unsafe { (*context).execution_ended() } {
                crate::run_stop::leave_on_ended();
            }
            if unsafe { crate::steps::take_many(context, 1, site) } {
                Ok(())
            } else {
                Err(1)
            }
        },
    ) {
        Ok(Some(words)) => {
            unsafe { dest.write(words) };
            0
        }
        Ok(None) => unsafe { bounds(context, site) },
        Err(status) => status,
    }
}

/// Publish the last completed element through its bounded read descriptor.
/// # Safety
/// The writer is a live engine frame and the checked Option destination is
/// disjoint, aligned, and has room for five words.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_writer_last(
    context: *mut Context,
    dest: *mut [u64; 5],
    writer: *const hirsel_core_layout::writer::SequenceFrame,
    site: u64,
) -> u8 {
    // SAFETY: the checked writer operand names its private frame.
    let frame = unsafe { &*writer };
    let root = unsafe { &*(frame.root as *const WriteRoot) };
    if let Some(words) = frame.last_option(writer as u64, root) {
        unsafe { dest.write(words) };
        return 0;
    }
    unsafe { causes::record(&mut *context, Cause::new(crate::cause::BOUNDS, site)) };
    1
}

#[cfg(test)]
mod tests {
    use super::*;
    use hirsel_core_layout::writer::{OVERFLOW, Sequence};

    #[test]
    fn indexed_lookup_uses_the_committed_frontier_and_root_width() {
        let table =
            hirsel_core_layout::writer::extent::table(&[], &hirsel_core_layout::FieldTy::Text)
                .unwrap();
        for width in [2u64, 4, 8] {
            let mut ctx = crate::context::new(65536);
            crate::causes::task_start(&mut ctx).unwrap();
            let first = 2 * width;
            let mut data = vec![0xaa; first as usize];
            let mut starts = Vec::new();
            for text in ["A", "four", ""] {
                starts.push(data.len() as u64);
                data.extend_from_slice(&(text.len() as u64).to_le_bytes()[..width as usize]);
                data.extend_from_slice(text.as_bytes());
            }
            let end = data.len() as u64;
            data.extend_from_slice(&[0xff; 8]);
            let mut root = WriteRoot {
                data: data.as_ptr() as u64,
                width,
                capacity: data.len() as u64,
                used: end,
                active: 0,
                failure: 0,
                build_id: 7,
            };
            let frame = SequenceFrame {
                root: (&raw mut root) as u64,
                start: 0,
                finished: 0,
                sequence: Sequence {
                    first,
                    count: 3,
                    end,
                    last_start: starts[2],
                },
            };
            root.active = (&raw const frame) as u64;
            let mut out = [u64::MAX; 5];
            for index in [0, 1, 2, 3, u64::MAX] {
                // SAFETY: the active frame, immutable extent table, backing bytes and output are live.
                assert_eq!(
                    unsafe {
                        hirsel_core_writer_completed(
                            &mut ctx,
                            &mut out,
                            &frame,
                            index,
                            table.as_ptr(),
                            table.len(),
                            0,
                        )
                    },
                    0
                );
                if index >= 3 {
                    assert_eq!(out, [0; 5]);
                } else {
                    let i = index as usize;
                    let len = starts.get(i + 1).copied().unwrap_or(end) - starts[i];
                    assert_eq!(out, [1, data.as_ptr() as u64 + starts[i], len, 0, width]);
                }
            }
        }
    }

    #[test]
    fn sequence_close_preflights_the_trailer_and_preserves_published_children() {
        let extent =
            hirsel_core_layout::writer::extent::table(&[], &hirsel_core_layout::FieldTy::Text)
                .unwrap();
        for width in [2usize, 4, 8] {
            for (indexed, overflow) in [(true, false), (true, true), (false, false)] {
                let mut ctx = crate::context::new(65536);
                crate::causes::task_start(&mut ctx).unwrap();
                let start = 1;
                let first = start + 2 * width;
                let mut data = vec![0xaa; first];
                for value in [b"abc".as_slice(), b"!"] {
                    data.extend_from_slice(&(value.len() as u64).to_le_bytes()[..width]);
                    data.extend_from_slice(value);
                }
                let end = data.len();
                let payload = data[first..].to_vec();
                data.resize(end + 2 * width, 0xee);
                let before = data.clone();
                let mut root = WriteRoot {
                    data: data.as_mut_ptr() as u64,
                    width: width as u64,
                    capacity: (data.len() - usize::from(overflow)) as u64,
                    used: end as u64,
                    active: 0,
                    failure: 0,
                    build_id: 17,
                };
                let mut frame = SequenceFrame {
                    root: (&raw mut root) as u64,
                    start: start as u64,
                    finished: 0,
                    sequence: Sequence {
                        first: first as u64,
                        count: 2,
                        end: end as u64,
                        last_start: (first + width + 3) as u64,
                    },
                };
                root.active = (&raw mut frame) as u64;
                let plain = u64::MAX.to_le_bytes();
                let table = if indexed { &extent[..] } else { &plain[..] };
                let (mut fit, mut id, mut at) = (0, 0, 0);
                // SAFETY: all engine storage, outputs and the immutable program survive the call.
                assert_eq!(
                    unsafe {
                        hirsel_core_writer_close_sequence(
                            &mut ctx,
                            &mut frame,
                            &mut fit,
                            &mut id,
                            &mut at,
                            table.as_ptr(),
                            table.len(),
                            0,
                        )
                    },
                    0
                );
                assert_eq!(data[first..end], payload);
                if overflow {
                    assert_eq!(
                        (fit, id, at, root.used, frame.finished, root.failure),
                        (0, 0, 0, end as u64, 0, OVERFLOW)
                    );
                    assert_eq!(data, before);
                } else {
                    assert_eq!(
                        (fit, id, at, root.active, frame.finished, root.failure),
                        (1, 17, start as u64, 0, 1, 0)
                    );
                    assert_eq!(data[0], 0xaa);
                    assert_eq!(&data[start..start + width], &2u64.to_le_bytes()[..width]);
                    assert_eq!(
                        &data[start + width..first],
                        &(payload.len() as u64).to_le_bytes()[..width]
                    );
                    if indexed {
                        assert_eq!(root.used as usize, end + 2 * width);
                        assert_eq!(&data[end..end + width], &0u64.to_le_bytes()[..width]);
                        assert_eq!(
                            &data[end + width..],
                            &(width as u64 + 3).to_le_bytes()[..width]
                        );
                    } else {
                        assert_eq!(root.used as usize, end);
                        assert_eq!(data[end..], before[end..]);
                    }
                }
            }
        }
    }

    #[test]
    fn scalar_receipt_requires_one_valid_leaf_and_revokes_the_frame() {
        use hirsel_core_layout::Scalar;
        for (scalar, bits, capacity, expected) in [
            (Scalar::F32, 0x7fc0_0001u64, 5, 0),
            (Scalar::Char, 0xd800, 5, BOUNDS),
            (Scalar::Bool, 2, 5, BOUNDS),
            (Scalar::U32, 42, 4, OVERFLOW),
        ] {
            let mut ctx = crate::context::new(65536);
            crate::causes::task_start(&mut ctx).unwrap();
            let mut data = [0xaa; 6];
            let mut root = WriteRoot {
                data: data.as_mut_ptr() as u64,
                width: 2,
                capacity,
                used: 1,
                active: 0,
                failure: 0,
                build_id: 17,
            };
            let mut frame = SequenceFrame {
                root: (&raw mut root) as u64,
                start: 1,
                sequence: Sequence::empty(0),
                finished: 0,
            };
            root.active = (&raw mut frame) as u64;
            let (mut fit, mut id, mut start) = (0, 0, 0);
            let input = bits.to_le_bytes();
            // The input, private frame and output places stay live across both calls.
            let mut emit =
                |frame: &mut SequenceFrame, fit: &mut u8, id: &mut u64, start: &mut u64| unsafe {
                    hirsel_core_writer_emit_leaf(
                        &mut ctx,
                        frame,
                        input.as_ptr(),
                        fit,
                        id,
                        start,
                        scalar.writer_leaf_code(),
                        0,
                    )
                };
            assert_eq!(
                emit(&mut frame, &mut fit, &mut id, &mut start),
                u8::from(expected == BOUNDS)
            );
            assert_eq!(root.failure, expected);
            if expected == 0 {
                assert_eq!(
                    (fit, id, start, root.active, frame.finished),
                    (1, 17, 1, 0, 1)
                );
                assert_eq!(&data[1..5], &input[..4]);
                assert_eq!((data[0], data[5]), (0xaa, 0xaa));
                assert_eq!(emit(&mut frame, &mut fit, &mut id, &mut start), 1);
                assert_eq!(&data[1..5], &input[..4]);
            } else {
                assert_eq!(data, [0xaa; 6]);
                assert_eq!(frame.finished, 0);
            }
        }
    }

    #[test]
    fn closing_text_patches_its_header_once_and_revokes_the_invocation() {
        for width in [2u64, 4, 8] {
            let mut ctx = crate::context::new(65536);
            crate::causes::task_start(&mut ctx).unwrap();
            let mut data = [0xaau8; 24];
            let start = 3;
            let payload = (start + width) as usize;
            data[payload..payload + 3].copy_from_slice(b"abc");
            let mut root = WriteRoot {
                data: data.as_mut_ptr() as u64,
                width,
                capacity: 24,
                used: payload as u64 + 3,
                active: 0,
                failure: 0,
                build_id: 17,
            };
            let mut frame = SequenceFrame {
                root: (&raw mut root) as u64,
                start,
                sequence: Sequence::empty(0),
                finished: 0,
            };
            root.active = (&raw mut frame) as u64;
            let (mut fit, mut id, mut at) = (0, 0, 0);
            // SAFETY: the active frame points to the live root and the three disjoint outputs are writable.
            unsafe {
                assert_eq!(
                    hirsel_core_writer_close_text(
                        &mut ctx, &mut frame, &mut fit, &mut id, &mut at, 0
                    ),
                    0
                );
            }
            assert_eq!(
                (fit, id, at, frame.finished, root.active),
                (1, 17, start, 1, 0)
            );
            assert_eq!(&data[3..payload], &3u64.to_le_bytes()[..width as usize]);
            assert_eq!(&data[..3], &[0xaa; 3]);
            assert_eq!(&data[payload..payload + 4], b"abc\xaa");
            let sealed = data;
            // SAFETY: the backing memory is live while the operation checks its revoked authority.
            unsafe {
                assert_eq!(
                    hirsel_core_writer_scalar(&mut ctx, &frame, 65, &mut fit, 0),
                    1
                );
            }
            assert_eq!(data, sealed);
            assert_eq!(root.failure, BOUNDS);
        }
    }

    #[test]
    fn text_appends_only_reserve_the_active_suffix_and_overflow_is_sticky() {
        let mut ctx = crate::context::new(65536);
        let mut data = [0xaau8; 10];
        let mut root = WriteRoot {
            data: data.as_mut_ptr() as u64,
            width: 2,
            capacity: 9,
            used: 2,
            active: 0,
            failure: 0,
            build_id: 7,
        };
        let frame = SequenceFrame {
            root: (&raw mut root) as u64,
            start: 0,
            sequence: Sequence::empty(0),
            finished: 0,
        };
        root.active = (&raw const frame) as u64;
        let s = "abc";
        let carrier = [s.as_ptr() as u64, 3, 3];
        let mut fit = 0;
        // SAFETY: the initialized frame owns this fixed buffer and all arguments live
        // through the call. The context records errors on the exceptional edge.
        unsafe {
            assert_eq!(
                hirsel_core_writer_push(&mut ctx, &frame, carrier.as_ptr(), &mut fit, 0),
                0
            );
            assert_eq!(fit, 1);
            assert_eq!(
                hirsel_core_writer_scalar(&mut ctx, &frame, '🦀' as u32, &mut fit, 0),
                0
            );
            assert_eq!(fit, 1);
            assert_eq!(root.used, 9);
            assert_eq!(
                hirsel_core_writer_scalar(&mut ctx, &frame, 65, &mut fit, 0),
                0
            );
            assert_eq!(fit, 0);
            let empty = [0; 3];
            assert_eq!(
                hirsel_core_writer_push(&mut ctx, &frame, empty.as_ptr(), &mut fit, 0),
                0
            );
        }
        assert_eq!(fit, 0);
        assert_eq!(root.failure, OVERFLOW);
        assert_eq!(root.used, 9);
        assert_eq!(&data[2..9], "abc🦀".as_bytes());
        assert_eq!([data[0], data[1], data[9]], [0xaa; 3]);
    }
}
