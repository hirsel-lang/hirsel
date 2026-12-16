use crate::tasks_tests::{layout, run};
use hirsel_rt_host::{crc, crc32, crc32c, sha1, sha256, sha512, work::*, xxh3};
use hirsel_rt_kernel::{
    Context, cause, causes, context,
    steps::*,
    tasks::{hirsel_core_join, hirsel_core_spawn},
};
use std::mem::MaybeUninit;
use std::sync::atomic::Ordering;

fn one_step_left() -> Context {
    let mut ctx = context::new(1 << 20);
    causes::task_start(&mut ctx).unwrap();
    // SAFETY: this test owns the context.
    assert!(unsafe { take_many(&mut ctx, SLICE - 1, 1) });
    ctx
}

#[test]
fn right_shift_dispatches_after_only_the_high_chunk() {
    unsafe extern "C" fn probe(_: *mut Context, result: *mut u8, input: *mut u8) -> u8 {
        // SAFETY: only this diagnostic sibling reads the suspended owner's span.
        unsafe {
            let bytes = input.cast::<*const u8>().read();
            assert_eq!(bytes.add(4097).read(), 4097u16 as u8);
            assert_eq!(bytes.add(4098).read(), 4097u16 as u8);
            assert_eq!(bytes.add(8193).read(), 0);
            result.cast::<u64>().write(1);
        }
        0
    }
    unsafe extern "C" fn owner(ctx: *mut Context, result: *mut u8, _: *mut u8) -> u8 {
        // SAFETY: the owner pins the buffer until the probe has returned.
        unsafe {
            let mut bytes = std::array::from_fn::<_, 8194, _>(|i| i as u8);
            let ptr = bytes.as_mut_ptr();
            let mut input = ptr.cast_const();
            assert!(take_many(ctx, SLICE - 1, 2));
            let h = hirsel_core_spawn(
                ctx,
                0,
                0,
                (&raw mut input).cast(),
                probe,
                layout::<*const u8, u64>(8),
                0,
            );
            assert!(!h.task.is_null());
            assert_eq!(hirsel_core_copy_work(ctx, ptr.add(1), ptr, 8193, 3), 0);
            assert!(bytes[1..].iter().enumerate().all(|(i, b)| *b == i as u8));
            assert_eq!((*ctx).steps, SLICE as i64 - 2);
            let joined = hirsel_core_join(ctx, h.task, result, 0);
            assert_eq!((joined.kind, joined.status), (0, 0));
        }
        0
    }
    let (observed, events) = run(owner, ());
    assert_eq!(observed, 1);
    assert_eq!(
        events
            .iter()
            .filter(|e| e.kind == hirsel_core_layout::event::STEP_SLICE)
            .count(),
        1
    );
}

#[test]
fn forward_overlap_and_unaligned_pattern_keep_phase_across_turn() {
    let mut bytes = std::array::from_fn::<_, 8194, _>(|i| i as u8);
    let mut ctx = one_step_left();
    // SAFETY: both overlapping spans are inside bytes. The pattern is separate.
    unsafe {
        let ptr = bytes.as_mut_ptr();
        assert_eq!(hirsel_core_copy_work(&mut ctx, ptr, ptr.add(1), 8193, 4), 0);
        assert!(
            bytes[..8193]
                .iter()
                .enumerate()
                .all(|(i, b)| *b == (i + 1) as u8)
        );
        assert!(take_many(&mut ctx, SLICE - 3, 5));
        assert_eq!(
            hirsel_core_fill_work(&mut ctx, ptr, b"abc".as_ptr(), 3, 2731, 6),
            0
        );
        assert!(bytes[..8193].chunks_exact(3).all(|c| c == b"abc"));
        assert_eq!(bytes[8193], 1);
        assert_eq!(ctx.steps, SLICE as i64 - 2);
        assert_eq!(
            hirsel_core_fill_work(
                &mut ctx,
                std::ptr::null_mut(),
                std::ptr::null(),
                0,
                u64::MAX,
                7
            ),
            0
        );
    }
}

#[test]
fn first_mismatch_still_spends_both_lengths_and_final_fraction() {
    let mut ctx = one_step_left();
    let mut bound = Slot::new();
    let mut order = 7;
    let input = [1u8; 4098];
    // SAFETY: all inputs, result and bound slot remain live across the call.
    unsafe {
        assert!(hirsel_core_step_enter(&mut ctx, bound.get(), 4));
        assert_eq!(
            hirsel_core_compare_work(
                &mut ctx,
                input.as_ptr(),
                4098,
                [2u8; 4098].as_ptr(),
                4098,
                &mut order,
                8
            ),
            0
        );
        assert_eq!(order, -1);
        assert_eq!(remaining(&ctx), Some(1));
        hirsel_core_step_leave(&mut ctx);
        assert_eq!(ctx.steps, SLICE as i64 - 2);
        for (len, expected) in [(0, 1), (4097, 1), (4098, 0)] {
            assert_eq!(
                hirsel_core_compare_work(
                    &mut ctx,
                    input.as_ptr(),
                    4098,
                    input.as_ptr(),
                    len,
                    &mut order,
                    9
                ),
                0
            );
            assert_eq!(order, expected);
        }
    }
}

#[test]
fn unequal_lengths_break_ties_only_after_the_split_common_prefix() {
    let a = [1u8; 4097];
    let mut b = [1u8; 4098];
    for (last, expected) in [(0, 1), (1, -1), (2, -1)] {
        b[a.len() - 1] = last;
        let mut ctx = one_step_left();
        let mut order = 7;
        // SAFETY: the inputs and private result remain live across the turn.
        unsafe {
            assert_eq!(
                hirsel_core_compare_work(
                    &mut ctx,
                    a.as_ptr(),
                    a.len() as u64,
                    b.as_ptr(),
                    b.len() as u64,
                    &mut order,
                    9,
                ),
                0
            );
        }
        assert_eq!(order, expected);
        assert_eq!(ctx.steps, SLICE as i64 - 2);
    }
}

#[test]
fn cancellation_after_first_copy_chunk_refunds_only_unspent_scope_credit() {
    let mut ctx = context::new(1 << 20);
    causes::task_start(&mut ctx).unwrap();
    let mut outer = Slot::new();
    let mut inner = Slot::new();
    let mut bytes = [7u8; 8193];
    let input = [9u8; 8193];
    // SAFETY: the test owns the context, live slots and private spans.
    unsafe {
        enter_import(&mut ctx);
        assert!(take_many(&mut ctx, 1023, 10));
        assert!(hirsel_core_step_enter(&mut ctx, outer.get(), 11));
        assert!(hirsel_core_step_enter(&mut ctx, inner.get(), 2));
        assert_eq!(
            hirsel_core_copy_work(&mut ctx, bytes.as_mut_ptr(), input.as_ptr(), 8193, 11),
            1
        );
        assert_eq!(bytes, [7; 8193]);
        let caught = hirsel_core_step_catch(&mut ctx);
        assert!(caught.caught);
        assert_eq!(caught.site, 11);
        assert_eq!(remaining(&ctx), Some(11));
        assert!(hirsel_core_step_enter(&mut ctx, inner.get(), 5));
        ctx.cancel_requested.store(true, Ordering::Release);
        assert_eq!(
            hirsel_core_copy_work(&mut ctx, bytes.as_mut_ptr(), input.as_ptr(), 8193, 12),
            1
        );
        assert_eq!(bytes[..4096], [9; 4096]);
        assert_eq!(bytes[4096..], [7; 4097]);
        let cause = ctx.causes.iter().next().unwrap();
        assert_eq!((cause.kind(), cause.site), (cause::CANCELLED, 12));
        assert_eq!(remaining(&ctx), Some(2));
        hirsel_core_step_leave(&mut ctx);
        assert_eq!(remaining(&ctx), Some(8));
        hirsel_core_step_leave(&mut ctx);
        leave_import(&mut ctx);
        assert_eq!(ctx.steps, SLICE as i64 - 1024);
    }
}

#[test]
fn strict_window_hits_leave_the_last_step_for_the_import_checkpoint() {
    let mut ctx = context::new(1 << 20);
    causes::task_start(&mut ctx).unwrap();
    let mut bound = Slot::new();
    let mut slot = MaybeUninit::<WorkCursor>::uninit();
    let mut bytes = *b"12345";
    let mut order = 7;
    // SAFETY: this task owns the context, cursor, bound and all private spans.
    unsafe {
        enter_import(&mut ctx);
        assert!(take_many(&mut ctx, 1018, 1));
        assert!(hirsel_core_step_enter(&mut ctx, bound.get(), 8));
        ctx.cancel_requested.store(true, Ordering::Release);
        assert_eq!(
            hirsel_core_work_begin(&mut ctx, slot.as_mut_ptr(), 9, 3, 1, 2),
            0
        );
        let mut row = slot.assume_init();
        assert_eq!(row.end, 9);
        assert_eq!(hirsel_core_work_next(&mut ctx, &mut row, 1), 0);
        assert_eq!(ctx.steps, 3);
        let ptr = bytes.as_mut_ptr();
        assert_eq!(hirsel_core_copy_work(&mut ctx, ptr.add(1), ptr, 4, 3), 0);
        assert_eq!(&bytes, b"11234");
        assert_eq!(
            hirsel_core_compare_work(&mut ctx, ptr, 5, ptr, 4, &mut order, 4),
            0
        );
        assert_eq!(order, 1);
        assert_eq!(ctx.steps, 1);
        assert_eq!(remaining(&ctx), Some(3));
        assert_eq!(
            hirsel_core_compare_work(&mut ctx, ptr, 4, ptr, 5, &mut order, 5),
            1
        );
        assert_eq!(order, 1);
        let cause = ctx.causes.iter().next().unwrap();
        assert_eq!((cause.kind(), cause.site), (cause::CANCELLED, 5));
        assert_eq!(remaining(&ctx), Some(2));
        hirsel_core_step_leave(&mut ctx);
        leave_import(&mut ctx);
        assert_eq!(ctx.steps, SLICE as i64 - 1024);
    }
}

#[test]
fn leaf_cursor_honours_weight_callback_and_early_finish() {
    let mut ctx = context::new(1 << 20);
    let mut slot = MaybeUninit::<WorkCursor>::uninit();
    let mut bound = Slot::new();
    // SAFETY: this test owns the cursor and reports each issued span once.
    unsafe {
        enter_import(&mut ctx);
        assert!(take_many(&mut ctx, 1020, 13));
        assert!(hirsel_core_step_enter(&mut ctx, bound.get(), 3000));
        assert_eq!(
            hirsel_core_work_begin(&mut ctx, slot.as_mut_ptr(), 16385, 3, 2, 14),
            0
        );
        let mut row = slot.assume_init();
        assert_eq!(row.end, 16);
        assert_eq!(hirsel_core_work_next(&mut ctx, &mut row, 0), 0);
        assert_eq!(row.end, 8208);
        assert_eq!(hirsel_core_work_next(&mut ctx, &mut row, 1), 0);
        assert_eq!(remaining(&ctx), Some(949));
        hirsel_core_step_leave(&mut ctx);
        leave_import(&mut ctx);
        assert_eq!(ctx.steps, SLICE as i64 - 3071);
    }
}

#[test]
fn nested_prepaid_progress_returns_credit_until_the_exact_import_boundary() {
    let mut ctx = context::new(1 << 20);
    causes::task_start(&mut ctx).unwrap();
    let mut cursor = MaybeUninit::<NestedWork>::uninit();
    let mut bound = Slot::new();
    // SAFETY: this task owns its live bound and refreshes the cursor after child work.
    unsafe {
        enter_import(&mut ctx);
        assert!(take_many(&mut ctx, 1016, 1));
        assert!(hirsel_core_step_enter(&mut ctx, bound.get(), 40));
        assert_eq!(
            hirsel_core_work_open(&mut ctx, cursor.as_mut_ptr(), 33, 3, 2, 2),
            0
        );
        let mut row = cursor.assume_init();
        assert_eq!((ctx.steps, row.end, remaining(&ctx)), (6, 33, Some(33)));
        assert_eq!(hirsel_core_work_progress(&mut ctx, &mut row, 17, 0), 0);
        assert_eq!((ctx.steps, remaining(&ctx)), (4, Some(33)));
        assert!(take_many(&mut ctx, 1, 3));
        assert_eq!(hirsel_core_work_progress(&mut ctx, &mut row, 17, 0), 0);
        assert_eq!((ctx.steps, row.end, remaining(&ctx)), (3, 33, Some(32)));
        ctx.cancel_requested.store(true, Ordering::Release);
        assert_eq!(hirsel_core_work_progress(&mut ctx, &mut row, 33, 0), 1);
        let cause = ctx.causes.iter().next().unwrap();
        assert_eq!((cause.kind(), cause.site), (cause::CANCELLED, 2));
        assert_eq!(remaining(&ctx), Some(32));
        hirsel_core_step_leave(&mut ctx);
        leave_import(&mut ctx);
        assert_eq!(ctx.steps, SLICE as i64 - 1024);
    }
}

#[test]
fn nested_cursor_refreshes_after_permutation_without_rounding_each_piece() {
    let mut ctx = context::new(1 << 20);
    let mut cursor = MaybeUninit::<NestedWork>::uninit();
    let mut bound = Slot::new();
    // SAFETY: progress is reported and refreshed around a separately paid row.
    unsafe {
        assert!(take_many(&mut ctx, SLICE - 70, 15));
        assert!(hirsel_core_step_enter(&mut ctx, bound.get(), 100));
        assert_eq!(
            hirsel_core_work_open(&mut ctx, cursor.as_mut_ptr(), 321, 5, 0, 16),
            0
        );
        let mut row = cursor.assume_init();
        assert_eq!(row.end, 321);
        assert_eq!(remaining(&ctx), Some(89));
        assert_eq!(hirsel_core_work_progress(&mut ctx, &mut row, 136, 0), 0);
        assert_eq!(hirsel_core_work_steps(&mut ctx, 0, 0, 64, 17), 0);
        assert_eq!(hirsel_core_work_progress(&mut ctx, &mut row, 136, 0), 0);
        assert_eq!(row.end, 192);
        assert_eq!(hirsel_core_work_progress(&mut ctx, &mut row, 192, 0), 0);
        assert_eq!(row.end, 321);
        assert_eq!(hirsel_core_work_progress(&mut ctx, &mut row, 321, 0), 0);
        assert_eq!(remaining(&ctx), Some(25));
        hirsel_core_step_leave(&mut ctx);
        assert_eq!(ctx.steps, SLICE as i64 - 5);
    }
}

#[test]
fn sha512_sibling_sees_one_block_before_a_split_block_resumes() {
    const DATA: [u8; 384] = [0xa7; 384];
    unsafe extern "C" fn probe(_: *mut Context, result: *mut u8, input: *mut u8) -> u8 {
        // SAFETY: the owner is suspended until this probe returns.
        unsafe {
            let state = input.cast::<*const [u64; 8]>().read();
            let mut first = [0u64; 8];
            sha512::hirsel_core_sha512_blocks(first.as_mut_ptr(), DATA.as_ptr(), 1);
            assert_eq!(state.read(), first);
            result.cast::<u64>().write(1);
        }
        0
    }
    unsafe extern "C" fn owner(ctx: *mut Context, result: *mut u8, _: *mut u8) -> u8 {
        // SAFETY: both private state arrays and input are live through join.
        unsafe {
            let mut state = [0u64; 8];
            let mut expected = state;
            let ptr = &raw mut state;
            let mut input = ptr.cast_const();
            assert!(take_many(ctx, SLICE - 5, 18));
            let h = hirsel_core_spawn(
                ctx,
                0,
                0,
                (&raw mut input).cast(),
                probe,
                layout::<*const [u64; 8], u64>(8),
                0,
            );
            assert!(!h.task.is_null());
            assert_eq!(
                hirsel_core_sha512_blocks_work(ctx, ptr.cast(), DATA.as_ptr(), 3, 19),
                0
            );
            assert_eq!((*ctx).steps, SLICE as i64 - 7);
            sha512::hirsel_core_sha512_blocks(expected.as_mut_ptr(), DATA.as_ptr(), 3);
            assert_eq!(state, expected);
            let joined = hirsel_core_join(ctx, h.task, result, 0);
            assert_eq!((joined.kind, joined.status), (0, 0));
        }
        0
    }
    assert_eq!(run(owner, ()).0, 1);
}

#[test]
fn split_checksums_and_stripes_match_whole_inputs() {
    let data = std::array::from_fn::<_, 8193, _>(|i| (i * 43 + i / 3) as u8);
    let ptr = data.as_ptr();
    let secret = std::array::from_fn::<_, 576, _>(|i| (i * 7) as u8);
    // SAFETY: immutable bytes cover every span and secret offset. Each
    // checksum or accumulator is a distinct, aligned local.
    unsafe {
        let mut crc = 17;
        assert_eq!(
            hirsel_core_crc32_work(&mut one_step_left(), &mut crc, ptr, 8193, 20),
            0
        );
        assert_eq!(crc, crc32::hirsel_core_crc32(17, ptr, 8193));
        crc = 23;
        assert_eq!(
            hirsel_core_crc32c_work(&mut one_step_left(), &mut crc, ptr, 8193, 21),
            0
        );
        assert_eq!(crc, crc32c::hirsel_core_crc32c(23, ptr, 8193));
        let mut wide = 41;
        assert_eq!(
            hirsel_core_crc64nvme_work(&mut one_step_left(), &mut wide, ptr, 8193, 22),
            0
        );
        assert_eq!(wide, crc::hirsel_core_crc64nvme(41, ptr, 8193));
        let mut stripes = [7u64; 8];
        let mut expected = stripes;
        xxh3::hirsel_core_xxh3_stripes(expected.as_mut_ptr(), ptr, secret.as_ptr(), 65);
        assert_eq!(
            hirsel_core_xxh3_stripes_work(
                &mut one_step_left(),
                stripes.as_mut_ptr(),
                ptr,
                secret.as_ptr(),
                65,
                23
            ),
            0
        );
        assert_eq!(stripes, expected);
        xxh3::hirsel_core_xxh3_blocks(expected.as_mut_ptr(), ptr, secret.as_ptr(), 7);
        assert_eq!(
            hirsel_core_xxh3_blocks_work(
                &mut one_step_left(),
                stripes.as_mut_ptr(),
                ptr,
                secret.as_ptr(),
                7,
                24
            ),
            0
        );
        assert_eq!(stripes, expected);
    }
}

#[test]
fn split_sha_preserves_padding_and_every_sub_block_phase() {
    let data = std::array::from_fn::<_, 1024, _>(|i| (i * 29 + i / 19) as u8);
    let ptr = data.as_ptr();
    // SAFETY: each state has the kernel's word count and inputs fit in data.
    unsafe {
        for len in [0, 1, 255, 256, 257, 311, 312, 319, 320, 1024] {
            let mut state = [9u32; 5];
            let mut expected = state;
            sha1::hirsel_core_sha1_blocks(expected.as_mut_ptr(), ptr, len);
            assert_eq!(
                hirsel_core_sha1_blocks_work(
                    &mut one_step_left(),
                    state.as_mut_ptr(),
                    ptr,
                    len,
                    25
                ),
                0
            );
            assert_eq!(state, expected, "len={len}");
        }
        let mut sha = [7u32; 5];
        let mut expected = sha;
        sha1::hirsel_core_sha1_compress(expected.as_mut_ptr(), ptr, 13);
        assert_eq!(
            hirsel_core_sha1_compress_work(&mut one_step_left(), sha.as_mut_ptr(), ptr, 13, 26),
            0
        );
        assert_eq!(sha, expected);
        let mut sha = [5u32; 8];
        let mut expected = sha;
        sha256::hirsel_core_sha256_blocks(expected.as_mut_ptr(), ptr, 13);
        assert_eq!(
            hirsel_core_sha256_blocks_work(&mut one_step_left(), sha.as_mut_ptr(), ptr, 13, 27),
            0
        );
        assert_eq!(sha, expected);
        let mut expected = [3u64; 8];
        sha512::hirsel_core_sha512_blocks(expected.as_mut_ptr(), ptr, 8);
        for tail in 1..=4 {
            let mut ctx = context::new(1 << 20);
            assert!(take_many(&mut ctx, SLICE - tail, 28));
            let mut state = [3u64; 8];
            assert_eq!(
                hirsel_core_sha512_blocks_work(&mut ctx, state.as_mut_ptr(), ptr, 8, 29),
                0
            );
            assert_eq!(state, expected, "tail={tail}");
            assert_eq!(ctx.steps, (SLICE - 32 + tail) as i64);
        }
    }
}

#[test]
fn dedicated_zero_preserves_holes_and_guards_across_page_map_batches() {
    use hirsel_rt_host::zero::hirsel_core_zero_work;
    use hirsel_rt_kernel::{block::Block, extent::page_bytes, host, task_heap::is_dedicated};

    let page = page_bytes();
    let bytes = 520 * page;
    let mut ctx = context::new(bytes as u64);
    let block = Block::new(&ctx, Some(bytes as u64), bytes, 8).unwrap();
    assert!(is_dedicated(block.pointer()));
    let ptr = block.pointer().as_ptr();
    let len = (bytes - 12) as u64;
    let before = ctx.steps;
    // SAFETY: the block exclusively owns these pages. Discard only inner
    // pages with no live data and check the guards before releasing it.
    unsafe {
        ptr.write_bytes(0xa5, bytes);
        let holes = [1, 2, 17, 510, 514, 518];
        for i in holes {
            assert!(host::discard(ptr.addr() + i * page, page).unwrap());
        }
        assert_eq!(
            hirsel_core_zero_work(&mut ctx, ptr, ptr.add(5), len, 12, 0, 17),
            0
        );
        if let Some(map) = host::sys::page_map() {
            use std::os::unix::fs::FileExt;
            for i in holes {
                let mut entry = [0; 8];
                map.read_exact_at(&mut entry, ((ptr.addr() / page + i) * 8) as u64)
                    .unwrap();
                assert_eq!(u64::from_ne_bytes(entry) >> 62, 0, "page {i} was backed");
            }
        }
        let data = std::slice::from_raw_parts(ptr, bytes);
        assert_eq!(&data[..5], &[0xa5; 5]);
        assert!(data[5..bytes - 7].iter().all(|&b| b == 0));
        assert_eq!(&data[bytes - 7..], &[0xa5; 7]);
    }
    assert_eq!(before - ctx.steps, len.div_ceil(4096) as i64);
    assert_eq!(ctx.available(), 0);
    drop(block);
    assert_eq!(ctx.available(), bytes as u64);
}
