use super::*;
use crate::{allocator::Descriptor, guest::*, imports::Row};
use hirsel_core_contained::admission::Allocator;
use std::cell::{Cell, RefCell};

const POLICY: Allocator<'static> = Allocator {
    heap_base: "base",
    start: 128,
    end: 131072,
    alignment: 8,
    state_bytes: 8,
    slot: 0,
    place_inputs: true,
    grow: true,
};

fn program(base: i32, mutable: bool, data: bool) -> Vec<u8> {
    let mut guest = b"\0asm\x01\0\0\0".to_vec();
    section(
        &mut guest,
        1,
        b"\x04\x60\x01\x7f\x01\x7f\x60\0\0\x60\x02\x7f\x7f\x01\x7e\x60\0\x01\x7f",
    );
    section(
        &mut guest,
        2,
        b"\x02\x03env\x03ram\x02\0\x01\x03env\x05alloc\0\0",
    );
    section(&mut guest, 3, &[6, 1, 2, 3, 3, 3, 2]);
    let mut global = vec![1, 0x7f, u8::from(mutable), 0x41];
    leb(i64::from(base), &mut global);
    global.push(0x0b);
    section(&mut guest, 6, &global);
    section(
        &mut guest,
        7,
        b"\x07\x04base\x03\0\x0b_initialize\0\x01\x03get\0\x02\x04trap\0\x03\x04more\0\x04\x04size\0\x05\x04edit\0\x06",
    );
    let mut code = vec![6];
    for body in [
        &[0, 0x41, 8, 0x10, 0, 0x1a, 0x0b][..],
        // Allocate while input is live, store to that allocation, then return the input.
        &[
            0, 0x41, 8, 0x10, 0, 0x41, 57, 0x3a, 0, 0, 0x20, 0, 0xad, 0x20, 1, 0xad, 0x42, 32,
            0x86, 0x84, 0x0b,
        ],
        &[0, 0, 0x0b],
        &[0, 0x41, 8, 0x10, 0, 0x0b],
        &[0, 0x3f, 0, 0x0b],
        &[
            0, 0x20, 0, 0x41, 33, 0x3a, 0, 0, 0x20, 0, 0xad, 0x20, 1, 0xad, 0x42, 32, 0x86, 0x84,
            0x0b,
        ],
    ] {
        code.push(body.len() as u8);
        code.extend(body);
    }
    section(&mut guest, 10, &code);
    if data {
        section(&mut guest, 11, b"\x01\0\x41\xff\0\x0b\x02ab");
    }
    guest
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Action {
    #[default]
    Normal,
    Offset(u32),
    OverlapInput,
    ReuseInput,
    GrowInput,
    PartialInput,
    Grow(u32),
    Repeat,
    Stale,
    Oom,
}

thread_local! {
    static ACTION:Cell<Action>=const {Cell::new(Action::Normal)};
    static LOG:RefCell<Vec<[u64;6]>>=const {RefCell::new(Vec::new())};
    static PRIOR:Cell<*mut std::ffi::c_void>=const {Cell::new(ptr::null_mut())};
    static CHARGE:Cell<u64>=const {Cell::new(0)};
}

unsafe extern "C" fn allocate(
    ctx: *mut Context,
    state: *mut std::ffi::c_void,
    token: *mut std::ffi::c_void,
    words: *mut u64,
    out: *mut u64,
    site: u64,
) -> u8 {
    unsafe {
        let [n, align, base, input, resume, prev] = words.cast::<[u64; 6]>().read();
        let cursor = state.cast::<u64>();
        LOG.with_borrow_mut(|log| log.push([cursor.read(), input, resume, prev, n, base]));
        assert_eq!((n, align, base), (8, 8, 128));
        let action = ACTION.get();
        if action == Action::GrowInput && input != 0 {
            if resume == 0 {
                out.write(1);
                return 3;
            }
            assert_eq!(prev, 1);
            out.write(65536);
            return 0;
        }
        if matches!(
            action,
            Action::Grow(_) | Action::Repeat | Action::Stale | Action::Oom
        ) {
            if resume == 0 {
                assert_eq!(hirsel_core_store_u32(ctx, token, 8, 12345, site), 0);
                cursor.write(cursor.read() + 1);
                CHARGE.set((*ctx).available());
                PRIOR.set(token);
                if action == Action::Oom {
                    crate::slots::FAIL_GROW.set(true);
                }
                out.write(if let Action::Grow(pages) = action {
                    u64::from(pages)
                } else {
                    1
                });
                return 3;
            }
            assert_ne!(token, PRIOR.get());
            assert_eq!(cursor.read(), 137);
            if action == Action::Stale {
                let mut size = 0;
                return hirsel_core_guest_size(ctx, PRIOR.get(), &mut size, site);
            }
            let mut size = 0;
            assert_eq!(hirsel_core_guest_size(ctx, token, &mut size, site), 0);
            let mut value = 0;
            assert_eq!(hirsel_core_load_u32(ctx, token, 8, &mut value, site), 0);
            assert_eq!(value, 12345);
            if prev == u64::from(u32::MAX) {
                assert_eq!(size, 65536);
                assert_eq!(CHARGE.get(), (*ctx).available());
            } else {
                assert_eq!((prev, size), (1, 131072));
                assert_eq!(CHARGE.get() - (*ctx).available(), 65536);
                for at in [65536, 65540, 131068] {
                    assert_eq!(hirsel_core_load_u32(ctx, token, at, &mut value, site), 0);
                    assert_eq!(value, 0);
                }
                if action == Action::Repeat {
                    out.write(1);
                    return 3;
                }
            }
            out.write(if size > 65536 { 65536 } else { 136 });
            return 0;
        }
        let offset = match action {
            Action::Offset(at) => u64::from(at),
            Action::OverlapInput if input == 0 => 136,
            Action::ReuseInput if input != 0 => {
                out.write(256);
                return 0;
            }
            Action::PartialInput if input != 0 => 136,
            _ => cursor.read().max(base),
        };
        cursor.write(offset + n);
        out.write(offset);
        0
    }
}

fn configured(policy: Allocator<'static>, maximum: u32, base: i32) -> &'static ModuleV4 {
    let guest = program(base, false, false);
    let code = artifact(
        &guest,
        Boundaries {
            imported: Some(PrivateMemory { maximum, ..PRIVATE }),
            allocator: Some(policy),
        },
    );
    let rows = Box::leak(Box::new([Row {
        namespace: b"env".as_ptr(),
        namespace_len: 3,
        field: b"alloc".as_ptr(),
        field_len: 5,
        lanes: [v4::LANE_U32].as_ptr(),
        param_count: 1,
        result: v4::LANE_U32,
        requesting: 0,
        reserved: [0; 6],
        invoke: allocate,
    }]));
    let artifact = unsafe { publish(Slab::new().leak(), &code) };
    let desc = Box::leak(Box::new(Descriptor {
        module: ModuleV4 {
            base: Module {
                artifact,
                len: code.len(),
                loan_area: ptr::null(),
                loan_area_len: 0,
                operations: &hirsel_core_contained_ops_named_v4,
            },
            imports: rows.as_ptr(),
            import_count: 1,
            mode: v4::MODE_TASK,
            reserved: [1, 0, 0, 0, 0, 0, 0],
            memory: b"memory".as_ptr(),
            memory_len: 6,
            initialize: b"_initialize".as_ptr(),
            initialize_len: 11,
        },
        name: policy.heap_base.as_ptr(),
        len: policy.heap_base.len(),
        end: policy.end,
        start: policy.start,
        alignment: policy.alignment,
        state_bytes: policy.state_bytes,
        slot: policy.slot,
        place_inputs: u8::from(policy.place_inputs),
        grow: u8::from(policy.grow),
        reserved: [0; 6],
    }));
    &desc.module
}

unsafe fn exchange(ctx: *mut Context, module: &ModuleV4) -> (u8, [u64; 3]) {
    let mut input = *b"abc";
    let parameter = Parameter {
        kind: ptr::null(),
        dir: false,
    };
    let mut call = byte_call(module, 3);
    call.call.parameters = &parameter;
    call.call.types = [abi::CONTAINED_ARG_VIEW, abi::CONTAINED_ARG_U8].as_ptr();
    call.call.count = 1;
    let mut args = [input.as_mut_ptr() as u64, 3];
    unsafe { get(ctx, &call, &mut args) }
}

#[test]
fn init_input_and_callback_share_one_allocator_until_trap() {
    let module = configured(POLICY, 2, 128);
    with_run(|ctx, _, _| unsafe {
        ACTION.set(Action::Normal);
        LOG.with_borrow_mut(Vec::clear);
        let before = (*ctx).available();
        for _ in 0..2 {
            let (status, out) = exchange(ctx, module);
            assert_eq!(status, 0);
            assert_eq!(take(ctx, out), b"abc");
            assert_eq!(
                LOG.take(),
                [
                    [0, 0, 0, 0, 8, 128],
                    [136, 1, 0, 0, 8, 128],
                    [144, 0, 0, 0, 8, 128]
                ]
            );
            assert_eq!(before - (*ctx).available(), 65536 + 72 + 8 + 2 * 16);
            assert_eq!(enter(ctx, &descriptor(module, b"trap"), None, 0), (2, 0));
            assert_eq!(before, (*ctx).available());
        }
    });
}

#[test]
fn heap_metadata_cannot_grant_a_region_or_overwrite_live_input() {
    let policy = Boundaries {
        allocator: Some(POLICY),
        ..IMPORT
    };
    assert!(check(&program(128, true, false), policy).is_err());
    assert!(check(&program(128, false, true), policy).is_err());
    for a in [
        Allocator {
            heap_base: "missing",
            ..POLICY
        },
        Allocator {
            alignment: 3,
            ..POLICY
        },
        Allocator { end: 128, ..POLICY },
        Allocator { slot: 1, ..POLICY },
    ] {
        assert!(
            check(
                &program(128, false, false),
                Boundaries {
                    allocator: Some(a),
                    ..IMPORT
                }
            )
            .is_err()
        );
    }
    let module = configured(POLICY, 2, 128);
    for action in [
        Action::Offset(120),
        Action::Offset(129),
        Action::Offset(65536),
        Action::OverlapInput,
    ] {
        with_run(|ctx, _, _| unsafe {
            let before = (*ctx).available();
            ACTION.set(action);
            let (status, out) = exchange(ctx, module);
            assert_eq!((status, out), (1, [u64::MAX; 3]));
            assert_eq!(before, (*ctx).available());
            let text = cause(ctx);
            assert_eq!(
                text,
                if action == Action::OverlapInput {
                    &b"overlapping contained allocation"[..]
                } else {
                    &b"contained allocation out of bounds"[..]
                }
            );
        });
    }
    let bad = configured(POLICY, 2, 65537);
    with_run(|ctx, _, _| unsafe {
        LOG.with_borrow_mut(Vec::clear);
        assert_eq!(exchange(ctx, bad), (1, [u64::MAX; 3]));
        assert!(LOG.take().is_empty());
    });
}

fn run_growth(action: Action, grow: bool) -> Vec<tasks::Event> {
    let module = configured(Allocator { grow, ..POLICY }, 4096, 128);
    traced(|ctx, _, _| unsafe {
        ACTION.set(Action::Normal);
        LOG.with_borrow_mut(Vec::clear);
        let before = (*ctx).available();
        assert_eq!(enter(ctx, &descriptor(module, b"size"), None, 0), (0, 1));
        LOG.with_borrow_mut(Vec::clear);
        let after_init = (*ctx).available();
        ACTION.set(action);
        let result = enter(ctx, &descriptor(module, b"more"), None, 0);
        let log = LOG.take();
        assert_eq!(log[0], [136, 0, 0, 0, 8, 128]);
        if !grow || action == Action::Repeat || action == Action::Stale {
            assert_eq!(result, (1, u64::MAX));
            assert_eq!(log.len(), if grow { 2 } else { 1 });
            assert_eq!(
                cause(ctx),
                if action == Action::Stale {
                    &b"invalid contained guest memory"[..]
                } else {
                    &b"invalid contained allocator"[..]
                }
            );
        } else {
            let success = action == Action::Grow(1);
            let prev = if success { 1 } else { u64::from(u32::MAX) };
            assert_eq!(log.len(), 2);
            assert_eq!(log[1], [137, 0, 1, prev, 8, 128]);
            assert_eq!(result, (0, if success { 65536 } else { 136 }));
            assert_eq!(
                after_init - (*ctx).available(),
                16 + if success { 65536 } else { 0 }
            );
            assert_eq!(enter(ctx, &descriptor(module, b"trap"), None, 0), (2, 0));
        }
        assert_eq!(before, (*ctx).available());
    })
}

#[test]
fn allocator_growth_requires_its_own_grant_and_fresh_single_resume() {
    run_growth(Action::Grow(1), false);
    run_growth(Action::Grow(1), true);
    run_growth(Action::Repeat, true);
    run_growth(Action::Stale, true);
}

#[test]
fn allocator_maximum_precedes_admission_and_only_budget_refusal_emits_capacity() {
    for pages in [4096, 2048] {
        let events = run_growth(Action::Grow(pages), true);
        let refusals = events
            .iter()
            .filter(|e| e.kind == tasks::CAPACITY)
            .map(|e| e.object)
            .collect::<Vec<_>>();
        assert_eq!(
            refusals,
            if pages == 2048 {
                vec![2048 * 65536]
            } else {
                vec![]
            }
        );
    }
}

#[test]
fn allocator_post_admission_failure_stops_run() {
    use hirsel_rt_kernel::{
        context,
        run_stop::{self, EndReason, Execution, ExecutionScope},
    };
    unsafe extern "C" fn body(ctx: *mut Context, _: *mut u8, input: *mut u8) -> u8 {
        unsafe {
            let module = &*input.cast::<*const ModuleV4>().read();
            ACTION.set(Action::Normal);
            assert_eq!(enter(ctx, &descriptor(module, b"size"), None, 0), (0, 1));
            ACTION.set(Action::Oom);
            let _ = enter(ctx, &descriptor(module, b"more"), None, 0);
            panic!("host failure resumed allocator");
        }
    }
    let module = configured(POLICY, 2, 128);
    let execution = Execution::contained();
    let run = foreign::Plan::new(false, &[], Default::default())
        .unwrap()
        .start()
        .unwrap();
    // SAFETY: pin the execution and run through dispatcher cleanup.
    unsafe {
        let _scope = ExecutionScope::enter(&execution);
        let mut ctx = context::new(1 << 24);
        causes::task_start(&mut ctx).unwrap();
        ctx.foreign = (&raw const run).cast();
        let before = ctx.available();
        let mut input = ptr::from_ref(module);
        let result = tasks::run_root_contained(
            &raw mut ctx,
            body,
            (&raw mut input).cast(),
            &mut 0,
            8,
            0,
            Default::default(),
        );
        assert_eq!(
            result,
            Err(EndReason::RunStop(run_stop::Stop::from_static(
                b"HostMemory"
            )))
        );
        assert!(!crate::slots::FAIL_GROW.get());
        assert!(!ctx.contained_active);
        foreign::contained::end_task(&raw mut ctx);
        assert_eq!(before, ctx.available());
        ctx.foreign = ptr::null();
    }
}

#[test]
fn placement_can_grow_before_copy_and_reuse_only_retired_input() {
    let module = configured(POLICY, 2, 128);
    with_run(|ctx, _, _| unsafe {
        ACTION.set(Action::Normal);
        let before = (*ctx).available();
        assert_eq!(enter(ctx, &descriptor(module, b"size"), None, 0), (0, 1));
        for action in [Action::GrowInput, Action::ReuseInput, Action::ReuseInput] {
            ACTION.set(action);
            let (status, out) = exchange(ctx, module);
            assert_eq!(status, 0);
            assert_eq!(take(ctx, out), b"abc");
            assert_eq!(enter(ctx, &descriptor(module, b"size"), None, 0), (0, 2));
        }
        assert_eq!(enter(ctx, &descriptor(module, b"trap"), None, 0), (2, 0));
        assert_eq!(before, (*ctx).available());
    });
    let partial = configured(Allocator { end: 140, ..POLICY }, 2, 128);
    with_run(|ctx, _, _| unsafe {
        ACTION.set(Action::PartialInput);
        LOG.with_borrow_mut(Vec::clear);
        assert_eq!(exchange(ctx, partial), (1, [u64::MAX; 3]));
        assert_eq!(cause(ctx), b"contained allocation out of bounds");
        assert_eq!(LOG.take(), [[0, 0, 0, 0, 8, 128], [136, 1, 0, 0, 8, 128]]);
    });
}

#[test]
fn owned_result_and_mutable_loan_publish_together() {
    let module = configured(POLICY, 2, 128);
    for (cap, cancel, expected) in [(3, false, 0), (3, true, 1), (2, false, 2)] {
        with_run(|ctx, _, _| unsafe {
            ACTION.set(Action::Normal);
            let before = (*ctx).available();
            let parameter = Parameter {
                kind: ptr::null(),
                dir: false,
            };
            let mut input = *b"abc";
            let mut args = [input.as_mut_ptr() as u64, 3];
            let mut call = byte_call(module, cap);
            call.call.name = b"edit".as_ptr();
            call.call.name_len = 4;
            call.call.parameters = &parameter;
            call.call.types = [abi::CONTAINED_ARG_MUT, abi::CONTAINED_ARG_U8].as_ptr();
            call.call.count = 1;
            CANCEL_STAGED.set(cancel);
            let (status, out) = get(ctx, &call, &mut args);
            assert_eq!(status, expected);
            if status == 0 {
                assert_eq!(&input, b"!bc");
                assert_eq!(take(ctx, out), b"!bc");
                assert_eq!(enter(ctx, &descriptor(module, b"trap"), None, 0), (2, 0));
            } else {
                assert_eq!(&input, b"abc");
                assert_eq!(out, [if cancel { u64::MAX } else { 1 }, u64::MAX, u64::MAX]);
            }
            assert_eq!(before, (*ctx).available());
        });
    }
}
