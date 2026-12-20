use super::*;
use crate::result::{BYTES, ByteCall, CANCEL_STAGED};
use hirsel_rt_kernel::{block, provider::Buffer};

fn leb(mut n: i64, bytes: &mut Vec<u8>) {
    loop {
        let low = (n & 127) as u8;
        n >>= 7;
        if (n == 0 && low < 64) || (n == -1 && low >= 64) {
            bytes.push(low);
            return;
        }
        bytes.push(low | 128);
    }
}

fn section(module: &mut Vec<u8>, id: u8, data: &[u8]) {
    assert!(data.len() < 128);
    module.extend([id, data.len() as u8]);
    module.extend(data);
}

fn returned(text: &[u8; 3], word: u64, prefix: &[u8]) -> &'static ModuleV4 {
    let mut guest =
        b"\0asm\x01\0\0\0\x01\x05\x01\x60\0\x01\x7e\x03\x02\x01\0\x05\x04\x01\x01\x01\x02".to_vec();
    section(&mut guest, 7, b"\x02\x06memory\x02\0\x03get\0\0");
    let mut body = vec![1, 0, 0];
    body.extend(prefix);
    for (i, &b) in text.iter().enumerate() {
        body.push(0x41);
        leb(128 + i as i64, &mut body);
        body.push(0x41);
        leb(i64::from(b), &mut body);
        body.extend([0x3a, 0, 0]);
    }
    body.push(0x42);
    leb(word as i64, &mut body);
    body.push(0x0b);
    body[1] = (body.len() - 2) as u8;
    section(&mut guest, 10, &body);
    published(&compile(&guest), v4::MODE_PER_CALL)
}

fn byte_call(module: &ModuleV4, cap: u32) -> ByteCall {
    ByteCall {
        call: Call {
            result: BYTES,
            ..descriptor(module, b"get")
        },
        cap,
        offset: 0,
        length: 32,
        reserved: [0; 2],
    }
}

unsafe fn get(ctx: *mut Context, call: &ByteCall, args: *mut Argument) -> (u8, [u64; 3]) {
    let mut out = [u64::MAX; 3];
    let status = unsafe {
        hirsel_core_contained_call_v4(
            ctx,
            ptr::from_ref(call).cast(),
            ptr::null_mut(),
            ptr::null(),
            args,
            out.as_mut_ptr(),
            73,
        )
    };
    (status, out)
}

unsafe fn take(ctx: *mut Context, out: [u64; 3]) -> Vec<u8> {
    let buffer = unsafe { ptr::from_ref(&out).cast::<Buffer>().read() };
    assert_eq!(buffer.len, buffer.capacity);
    if buffer.len == 0 {
        assert!(buffer.data.is_null());
        return vec![];
    }
    unsafe {
        let bytes = std::slice::from_raw_parts(buffer.data, buffer.len).to_vec();
        block::free_in(
            &*ctx,
            ptr::NonNull::new(buffer.data).unwrap(),
            round8(buffer.len as u64),
        );
        bytes
    }
}

#[test]
fn same_scalar_word_distinct_owned_results_survive_per_call_disposal() {
    let word = (3 << 32) | 128;
    let modules = [returned(b"yes", word, &[]), returned(b"no!", word, &[])];
    with_run(|ctx, _| unsafe {
        let before = (*ctx).available();
        let buffers = modules.map(|module| {
            let mut scalar = descriptor(module, b"get");
            scalar.result = abi::CONTAINED_RESULT_I64;
            assert_eq!(enter(ctx, &scalar, None, 0), (0, word));
            let (status, out) = get(ctx, &byte_call(module, 3), ptr::null_mut());
            assert_eq!(status, 0);
            out
        });
        assert_eq!(before - (*ctx).available(), 16);
        assert_eq!(take(ctx, buffers[0]), b"yes");
        assert_eq!(take(ctx, buffers[1]), b"no!");
        assert_eq!(before, (*ctx).available());
    });
}

#[test]
fn final_memory_bounds_cap_and_unsigned_packed_layout() {
    for (at, len, cap, grow, ok) in [
        (65536u32, 0u32, 0, false, true),
        (65537, 0, 0, false, false),
        (65536, 1, 1, false, false),
        (65536, 1, 1, true, true),
        (128, u32::MAX, u32::MAX, false, false),
        (u32::MAX, 2, 2, false, false),
        (128, 3, 2, false, false),
        (128, 3, 3, false, true),
    ] {
        let module = returned(
            b"yes",
            (u64::from(at) << 32) | u64::from(len),
            if grow { &[0x41, 1, 0x40, 0, 0x1a] } else { &[] },
        );
        let call = ByteCall {
            offset: 32,
            length: 0,
            ..byte_call(module, cap)
        };
        with_run(|ctx, _| unsafe {
            let before = (*ctx).available();
            let (status, out) = get(ctx, &call, ptr::null_mut());
            if ok {
                assert_eq!(status, 0);
                assert_eq!(
                    take(ctx, out),
                    match len {
                        0 => &[][..],
                        1 => &[0][..],
                        _ => b"yes",
                    }
                );
            } else {
                assert_eq!(
                    (status, out),
                    (2, [u64::from(v4::MEMORY_OUT_OF_BOUNDS), u64::MAX, u64::MAX])
                );
            }
            assert_eq!((*ctx).available(), before);
        });
    }
}

#[test]
fn cancellation_after_staging_refunds_and_publishes_nothing() {
    let call = byte_call(returned(b"yes", (3 << 32) | 128, &[]), 3);
    with_run(|ctx, _| unsafe {
        let before = (*ctx).available();
        CANCEL_STAGED.set(true);
        assert_eq!(get(ctx, &call, ptr::null_mut()), (1, [u64::MAX; 3]));
        assert!(!CANCEL_STAGED.get());
        assert_eq!((*ctx).available(), before);
        assert_eq!(
            (*ctx).causes.iter().next().unwrap().kind(),
            hirsel_rt_kernel::cause::CANCELLED
        );
    });
}

use hirsel_core_contained::admission::{self, Boundaries, Lane, Lanes, PrivateMemory};
struct Functions;
impl admission::Bindings for Functions {
    type Target = String;
    fn bound(&self, name: &str) -> bool {
        name == "env"
    }
    fn resolve(&mut self, _: &str, field: &str) -> Result<(Lanes, String), String> {
        Ok((
            Lanes {
                state: None,
                params: vec![Lane::U32],
                result: Some(Lane::U32),
                requesting: false,
            },
            field.to_owned(),
        ))
    }
    fn check(&mut self, _: &String) -> Result<(), String> {
        Ok(())
    }
    fn namespaces(&self) -> Vec<String> {
        Vec::new()
    }
}
const PRIVATE: PrivateMemory<'static> = PrivateMemory {
    namespace: "env",
    field: "ram",
    initial: 1,
    maximum: 2,
};
const IMPORT: Boundaries<'static> = Boundaries {
    imported: Some(PRIVATE),
    allocator: None,
};

fn check<'a>(
    guest: &'a [u8],
    policy: Boundaries<'_>,
) -> Result<admission::CheckedModule<'a, String>, String> {
    admission::admit_with(
        guest,
        admission::content_pin(guest),
        "test.wasm",
        "test",
        admission::Names {
            memory: "memory",
            initialize: "",
            loans: "",
            owned: true,
        },
        |_| {
            Ok(Some(admission::Reached {
                exports: vec![],
                loans: policy.allocator.is_some_and(|a| a.place_inputs),
            }))
        },
        &mut Functions,
        policy,
    )
}

fn artifact(guest: &[u8], policy: Boundaries<'_>) -> Vec<u8> {
    let checked = check(guest, policy).unwrap();
    assert_ne!(checked.engine_bytes(), guest);
    hirsel_core_contained::compile::precompile(&compiler(), &checked).unwrap()
}

fn imported(ty: &[u8]) -> Vec<u8> {
    let mut guest = b"\0asm\x01\0\0\0".to_vec();
    section(
        &mut guest,
        2,
        &[&b"\x01\x03env\x03ram\x02"[..], ty].concat(),
    );
    guest
}

#[test]
fn memory_admission_is_explicit_compatible_and_separate_from_functions() {
    let mut defined = b"\0asm\x01\0\0\0".to_vec();
    section(&mut defined, 5, &[1, 1, 1, 2]);
    section(&mut defined, 7, b"\x01\x06memory\x02\0");
    let checked = check(&defined, Boundaries::default()).unwrap();
    assert_eq!(checked.engine_bytes(), defined);
    let guest = imported(&[1, 2, 8]);
    assert!(
        check(&guest, Boundaries::default())
            .err()
            .unwrap()
            .contains("an imported memory")
    );
    for m in [
        PRIVATE,
        PrivateMemory {
            initial: 2,
            maximum: 9,
            ..PRIVATE
        },
        PrivateMemory {
            initial: 3,
            ..PRIVATE
        },
        PrivateMemory {
            initial: 2,
            namespace: "other",
            ..PRIVATE
        },
        PrivateMemory {
            initial: 2,
            field: "other",
            ..PRIVATE
        },
    ] {
        assert!(
            check(
                &guest,
                Boundaries {
                    imported: Some(m),
                    allocator: None
                }
            )
            .is_err()
        );
    }
    for (initial, maximum) in [(2, 4), (3, 8)] {
        let policy = Boundaries {
            imported: Some(PrivateMemory {
                initial,
                maximum,
                ..PRIVATE
            }),
            allocator: None,
        };
        let checked = check(&guest, policy).unwrap();
        assert!(
            checked
                .engine_bytes()
                .windows(6)
                .any(|s| s == [5, 4, 1, 1, initial as u8, maximum as u8])
        );
    }
    for ty in [&[3, 1, 2][..], &[4, 1], &[5, 1, 2]] {
        assert!(check(&imported(ty), IMPORT).is_err());
    }
    let mut multi = imported(&[0, 1]);
    section(&mut multi, 5, &[1, 0, 1]);
    assert!(check(&multi, IMPORT).is_err());
    let mut mixed = b"\0asm\x01\0\0\0\x01\x06\x01\x60\x01\x7f\x01\x7f".to_vec();
    section(
        &mut mixed,
        2,
        b"\x03\x03env\x01a\0\0\x03env\x03ram\x02\0\x01\x03env\x01b\0\0",
    );
    let checked = check(&mixed, IMPORT).unwrap();
    assert_eq!(
        checked
            .imports
            .iter()
            .map(|r| r.target.as_str())
            .collect::<Vec<_>>(),
        ["a", "b"]
    );
    let _ = artifact(&mixed, IMPORT);
}

fn isolated(bad_data: bool, trap_init: bool) -> Vec<u8> {
    let mut guest = b"\0asm\x01\0\0\0".to_vec();
    section(&mut guest, 1, b"\x03\x60\0\x01\x7f\x60\0\0\x60\0\x01\x7e");
    section(&mut guest, 2, b"\x01\x03env\x03ram\x02\0\x01");
    section(&mut guest, 3, &[5, 0, 0, 0, 1, 2]);
    section(
        &mut guest,
        7,
        b"\x05\x04grow\0\0\x04size\0\x01\x04trap\0\x02\x0b_initialize\0\x03\x03get\0\x04",
    );
    let mut code = vec![5];
    for body in [
        &[0, 0x41, 1, 0x40, 0, 0x0b][..],
        &[0, 0x3f, 0, 0x0b],
        &[0, 0x41, 1, 0x41, 42, 0x3a, 0, 0, 0, 0x0b],
        if trap_init {
            &[0, 0x41, 1, 0x41, 17, 0x3a, 0, 0, 0, 0x0b]
        } else {
            &[0, 0x0b]
        },
        &[0, 0x42, 0x80, 0x80, 0x80, 0x80, 0x20, 0x0b],
    ] {
        code.push(body.len() as u8);
        code.extend(body);
    }
    section(&mut guest, 10, &code);
    let mut data = vec![1, 0, 0x41];
    leb(if bad_data { 65536 } else { 0 }, &mut data);
    data.extend([0x0b, 1, 11]);
    section(&mut guest, 11, &data);
    artifact(&guest, IMPORT)
}

#[test]
fn private_instances_have_independent_growth_and_reset_after_trap() {
    let module = published(&isolated(false, false), v4::MODE_OWNED);
    with_run(|ctx, _| unsafe {
        let before = (*ctx).available();
        let (sa, a) = make(ctx, module);
        let (sb, b) = make(ctx, module);
        assert_eq!((sa, sb), (0, 0));
        assert_eq!(before - (*ctx).available(), 2 * 65536);
        let run = |key: &InstanceKey, name| enter(ctx, &descriptor(module, name), Some(key), 0);
        assert_eq!(run(&a, b"grow"), (0, 1));
        assert_eq!(run(&a, b"grow"), (0, u64::from(u32::MAX)));
        assert_eq!(run(&a, b"size"), (0, 2));
        assert_eq!(run(&b, b"size"), (0, 1));
        assert_eq!(before - (*ctx).available(), 3 * 65536);
        let address = |k: &InstanceKey| {
            let live = &Instances::of(&mut *ctx, module).live[k];
            live.memory.data_ptr(live.store.as_ref().unwrap())
        };
        let old = address(&a);
        assert_ne!(old, address(&b));
        assert_eq!(run(&a, b"trap"), (2, 0));
        assert_eq!(before - (*ctx).available(), 65536);
        let (sc, c) = make(ctx, module);
        assert_eq!(sc, 0);
        assert_eq!(old, address(&c));
        for key in [b, c] {
            let call = byte_call(module, 2);
            let mut out = [u64::MAX; 3];
            assert_eq!(
                hirsel_core_contained_call_v4(
                    ctx,
                    ptr::from_ref(&call).cast(),
                    ptr::null_mut(),
                    &key,
                    ptr::null_mut(),
                    out.as_mut_ptr(),
                    73
                ),
                0
            );
            assert_eq!(take(ctx, out), [11, 0]);
            assert_eq!(close(ctx, module, key), 0);
        }
        assert_eq!(before, (*ctx).available());
    });
}

#[test]
fn exact_initial_and_result_charges_and_failed_initialization_refund() {
    for (data, init, expected) in [(true, false, 1), (false, true, 0)] {
        let module = published(&isolated(data, init), v4::MODE_OWNED);
        with_run(|ctx, _| unsafe {
            let before = (*ctx).available();
            let (status, key) = make(ctx, module);
            assert_eq!((status, key.id), (2, expected));
            assert_eq!((*ctx).available(), before);
            assert!(Instances::of(&mut *ctx, module).live.is_empty());
        });
    }
    let module = published(&isolated(false, false), v4::MODE_PER_CALL);
    for available in [65535, 65536, 65543, 65544] {
        with_run(|ctx, _| unsafe {
            let payer = (*ctx).current.payer();
            let held = (*ctx).available() - available;
            assert!(payer.admit(Some(held)).is_ok());
            let (status, out) = get(ctx, &byte_call(module, 2), ptr::null_mut());
            if available == 65544 {
                assert_eq!(status, 0);
                assert_eq!(take(ctx, out), [11, 0]);
            } else {
                assert_eq!((status, out), (1, [u64::MAX; 3]));
                assert_eq!(
                    (*ctx).causes.iter().next().unwrap().kind(),
                    hirsel_rt_kernel::cause::CAPACITY
                );
            }
            assert_eq!((*ctx).available(), available);
            payer.refund(held);
        });
    }
}

#[path = "allocation_tests.rs"]
mod allocation_tests;

#[test]
fn owned_result_charges_exact_copy_steps_and_refuses_a_short_window() {
    let module = returned(b"yes", (16385 << 32) | 128, &[]);
    let call = byte_call(module, 16385);
    let scalar = Call {
        result: abi::CONTAINED_RESULT_I64,
        ..descriptor(module, b"get")
    };
    with_run(|ctx, _| unsafe {
        let before = (*ctx).available();
        let mut bound = steps::Slot::new();
        assert!(steps::hirsel_core_step_enter(ctx, bound.get(), 128));
        assert_eq!(enter(ctx, &scalar, None, 0), (0, (16385 << 32) | 128));
        let guest_steps = 128 - steps::remaining(&*ctx).unwrap();
        steps::leave(&mut *ctx);
        for extra in [1, 2] {
            assert!(steps::hirsel_core_step_enter(
                ctx,
                bound.get(),
                guest_steps + extra
            ));
            let (status, out) = get(ctx, &call, ptr::null_mut());
            assert_eq!(steps::remaining(&*ctx), Some(0));
            if extra == 1 {
                assert_eq!((status, out), (1, [u64::MAX; 3]));
                let caught = steps::hirsel_core_step_catch(ctx);
                assert!(caught.caught);
                assert_eq!(caught.site, 73);
            } else {
                assert_eq!(status, 0);
                assert_eq!(before - (*ctx).available(), 16392);
                let bytes = take(ctx, out);
                assert_eq!(&bytes[..3], b"yes");
                assert_eq!(bytes.len(), 16385);
                steps::leave(&mut *ctx);
            }
            assert_eq!(before, (*ctx).available());
        }
    });
}
