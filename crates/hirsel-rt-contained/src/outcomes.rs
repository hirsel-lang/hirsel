//! FFI-13/14 outcomes observed at the image boundary with real Wasm entries.
use super::*;

fn instruction(body: &[u8]) -> Vec<u8> {
    // go() -> unit, other() -> i32. Table[0] holds other, table[1] is null.
    let mut guest = b"\0asm\x01\0\0\0\
        \x01\x08\x02\x60\0\0\x60\0\x01\x7f\x03\x03\x02\0\x01\
        \x04\x04\x01\x70\0\x02\x05\x03\x01\0\x01\
        \x07\x0f\x02\x06memory\x02\0\x02go\0\0\
        \x09\x07\x01\0\x41\0\x0b\x01\x01"
        .to_vec();
    let n = body.len() as u8;
    guest.extend([10, n + 9, 2, n + 2, 0]);
    guest.extend(body);
    guest.extend([11, 4, 0, 0x41, 1, 11]);
    guest
}

#[test]
fn nine_instruction_traps_return_in_order_and_refund_every_entry() {
    let instructions: &[&[u8]] = &[
        &[0],                                                          // unreachable
        &[0x41, 0x7f, 0x28, 2, 0, 0x1a],                               // i32.load(-1)
        &[0x41, 2, 0x11, 0, 0], // indirect call out of bounds
        &[0x41, 1, 0x11, 0, 0], // null
        &[0x41, 0, 0x11, 0, 0], // wrong signature
        &[0x41, 0x80, 0x80, 0x80, 0x80, 0x78, 0x41, 0x7f, 0x6d, 0x1a], // MIN / -1
        &[0x41, 1, 0x41, 0, 0x6d, 0x1a], // divide by zero
        &[0x43, 0, 0, 0xc0, 0x7f, 0xa8, 0x1a], // truncate NaN
        &[0x10, 0],             // recursive call
    ];
    for (tag, body) in instructions.iter().enumerate() {
        let module = published(&compile(&instruction(body)), v4::MODE_TASK);
        let mut go = descriptor(module, b"go");
        go.result = abi::CONTAINED_RESULT_UNIT;
        with_run(|ctx, _, _| unsafe {
            let before = (*ctx).available();
            let primary = (*ctx).primary.as_ref().unwrap().as_ptr();
            for _ in 0..2 {
                assert_eq!(enter(ctx, &go, None, 0), (2, tag as u64));
                assert_eq!((*ctx).available(), before);
                assert!((*ctx).causes.is_empty());
                assert_eq!((*ctx).primary.as_ref().unwrap().as_ptr(), primary);
                assert!(Instances::of(&mut *ctx, module).live.is_empty());
            }
        });
    }
}

#[test]
fn active_segment_and_initialize_stops_never_publish_an_owned_key() {
    let mut segment = instruction(&[]);
    segment.extend([11, 7, 1, 0, 0x41, 0x7f, 11, 1, 42]);
    let mut init = instruction(&[0]);
    let at = init.windows(3).position(|w| w == b"\x02go").unwrap();
    init[at - 11] += 9; // export section grows by nine bytes
    init.splice(at..at + 3, *b"\x0b_initialize");
    for (guest, tag) in [(segment, 1), (init, 0)] {
        let module = published(&compile(&guest), v4::MODE_OWNED);
        with_run(|ctx, _, _| unsafe {
            let before = (*ctx).available();
            let mut key = InstanceKey {
                id: 99,
                generation: 88,
            };
            assert_eq!(
                hirsel_core_contained_instantiate_v4(ctx, &module.base, &mut key, 73),
                2
            );
            assert_eq!((key.id, key.generation), (tag, 88));
            assert_eq!((*ctx).available(), before);
            assert!((*ctx).causes.is_empty());
        });
    }
}

unsafe fn push(
    ctx: *mut Context,
    export: &Call,
    arg: u64,
    state: Option<&mut HostTally>,
) -> (u8, u64) {
    let mut loan = [1u8, 2, 3, 4];
    let mut args = [[arg, 0], [loan.as_mut_ptr() as u64, 4]];
    let mut word = u64::MAX;
    let state = state.map_or(ptr::null_mut(), |s| ptr::from_mut(s).cast());
    // SAFETY: the two argument rows and exclusive destinations span this call.
    let status = unsafe {
        hirsel_core_contained_call_v4(
            ctx,
            export,
            state,
            ptr::null(),
            args.as_mut_ptr(),
            &mut word,
            73,
        )
    };
    assert_eq!(loan, [1, 2, 3, 4]);
    (status, word)
}

#[test]
fn completed_requests_and_post_callback_instruction_trap_are_distinct() {
    let mut guest = HOST_STATE_GUEST.to_vec();
    // Replace global.set 0 after the callback with unreachable and nop.
    let at = guest.windows(2).position(|w| w == [0x24, 0]).unwrap();
    guest[at..at + 2].copy_from_slice(&[0, 1]);
    let (_, export) = stateful_guest(&guest);
    with_run(|ctx, _, _| unsafe {
        let before = (*ctx).available();
        for (arg, word) in [(9, 0), (STEP_TRAP_FLAG | 9, 10)].into_iter().chain(
            [0, 7, 256, 1 << 31, u32::MAX].map(|code| {
                (
                    STEP_EXIT_FLAG | (u64::from(code) << 8) | 9,
                    (u64::from(code) << 32) | 9,
                )
            }),
        ) {
            let mut tally = HostTally {
                total: 12,
                calls: 0,
            };
            assert_eq!(push(ctx, &export, arg, Some(&mut tally)), (2, word));
            assert_eq!((tally.total, tally.calls), (21, 1));
            assert!((*ctx).causes.is_empty());
            assert_eq!((*ctx).available(), before);
        }
    });
}

#[test]
fn invalid_area_discards_only_stateful_instances_but_a_trap_discards_both() {
    for trap in [false, true] {
        let mut guest = HOST_STATE_GUEST.to_vec();
        let at = guest.windows(3).position(|w| w == [0x41, 0x80, 8]).unwrap();
        guest[at..at + 3].copy_from_slice(if trap { &[0, 1, 1] } else { &[0x41, 0x80, 0] });
        let (module, export) = stateful_guest(&guest);
        with_run(|ctx, _, _| unsafe {
            let before = (*ctx).available();
            for stateful in [false, true] {
                let mut tally = HostTally::default();
                let result = push(ctx, &export, 9, stateful.then_some(&mut tally));
                if trap {
                    assert_eq!(result, (2, 0));
                } else {
                    assert_eq!(result, (1, u64::MAX));
                    assert_eq!(cause(ctx), b"contained loan area out of bounds");
                }
                assert_eq!(tally.calls, 0);
                let keep = !trap && !stateful;
                assert_eq!(before - (*ctx).available(), if keep { 65536 } else { 0 });
                assert_eq!(
                    Instances::of(&mut *ctx, module).pinned.len(),
                    usize::from(keep)
                );
            }
        });
    }
}

#[test]
fn explicit_release_reports_a_trap_and_mechanical_cleanup_consumes_once() {
    // make() returns pointer 16. free(pointer) traps.
    let code = compile(
        b"\0asm\x01\0\0\0\
        \x01\x09\x02\x60\0\x01\x7f\x60\x01\x7f\0\
        \x03\x03\x02\0\x01\x05\x03\x01\0\x01\
        \x07\x18\x03\x06memory\x02\0\x04make\0\0\x04free\0\x01\
        \x0a\x0a\x02\x04\0\x41\x10\x0b\x03\0\0\x0b",
    );
    let module = published(&code, v4::MODE_TASK);
    let mut free = Box::new(descriptor(module, b"free"));
    let kind = Box::leak(Box::new(Kind {
        release: hirsel_core_contained_thunk,
        waits: false,
        interface: 0,
        contained: &raw const *free,
    }));
    free.parameters = Box::leak(Box::new(Parameter { kind, dir: false }));
    free.types = [abi::CONTAINED_ARG_HANDLE, 0].as_ptr();
    free.count = 1;
    free.release = true;
    free.result = abi::CONTAINED_RESULT_UNIT;
    let free = Box::leak(free);
    let mut maker = descriptor(module, b"make");
    maker.new_kind = kind;
    maker.result = abi::CONTAINED_RESULT_NEW;
    with_run(|ctx, run, _| unsafe {
        let before = (*ctx).available();
        let cleanup = |ordinal: u64| {
            foreign::hirsel_core_foreign_cleanup(
                ctx,
                (&raw const ordinal).cast(),
                [0, 0].as_ptr(),
                2,
            );
            assert!(run.handles.owner(ordinal).is_none());
            assert!((*ctx).causes.is_empty());
        };
        let mut last = None;
        for explicit in [true, false] {
            let (status, ordinal) = enter(ctx, &maker, None, 0);
            assert_eq!(status, 0);
            let key = run.handles.owner(ordinal).unwrap().1;
            assert_ne!(last, Some(key));
            last = Some(key);
            assert_eq!(before - (*ctx).available(), 65536);
            // Delivery refuses the duplicate pointer without publishing it.
            assert_eq!(enter(ctx, &maker, None, 0), (1, u64::MAX));
            assert_eq!(cause(ctx), b"foreign pointer already held");
            if explicit {
                assert_eq!(enter(ctx, free, None, ordinal), (2, 0));
                assert!(run.handles.owner(ordinal).is_some());
            }
            cleanup(ordinal);
            cleanup(ordinal);
            assert_eq!((*ctx).available(), before);
            assert_eq!(enter(ctx, free, None, ordinal), (1, u64::MAX));
            assert_eq!(cause(ctx), b"foreign handle released");
        }
    });
}
