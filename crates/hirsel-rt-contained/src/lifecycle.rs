use super::{Module, ModuleV4};
use crate::owned::{hirsel_core_contained_drop_v4, hirsel_core_contained_instantiate_v4};
use crate::{proof::root, *};
use hirsel_core_layout::abi_layout::contained_v4 as v4;
use hirsel_rt_kernel::foreign::{Kind, Parameter};
use hirsel_rt_kernel::provider::{Outcome, Provider, Request, Step, Wait};
use std::ptr;

#[unsafe(no_mangle)]
unsafe extern "C" fn hirsel_rt_provider_os_wait(_: *mut u8, _: *mut Request, _: u64) -> Wait {
    panic!("unexpected provider wait")
}
#[unsafe(no_mangle)]
unsafe extern "C" fn hirsel_rt_provider_os_deliver(
    _: *mut u8,
    _: *mut Request,
    _: Outcome,
) -> Outcome {
    panic!("unexpected provider delivery")
}
#[unsafe(no_mangle)]
unsafe fn hirsel_rt_provider_issue(_: &Provider, _: *mut Request, _: u64) -> Step {
    panic!("unexpected provider issue")
}

#[unsafe(no_mangle)]
unsafe fn hirsel_rt_foreign_host_root(_: *const Context, _: u64) -> Option<(i32, bool)> {
    panic!("unexpected directory grant")
}

fn counter(step: u8) -> Vec<u8> {
    let mut guest = b"\x00asm\x01\x00\x00\x00\
        \x01\x0a\x02\x60\x00\x01\x7f\x60\x01\x7f\x01\x7f\
        \x03\x04\x03\x00\x00\x01\x05\x03\x01\x00\x01\
        \x06\x06\x01\x7f\x01\x41\x00\x0b\
        \x07\x1f\x04\x06memory\x02\x00\x04next\x00\x00\x04make\x00\x01\x04take\x00\x02\
        \x0a\x17\x03\x0b\x00\x23\x00\x41"
        .to_vec();
    guest.extend([step, 0x6a, 0x24, 0, 0x23, 0, 0x0b]);
    guest.extend(b"\x04\x00\x41\x10\x0b\x04\x00\x10\x00\x0b");
    compile(&guest)
}

fn compile(guest: &[u8]) -> Vec<u8> {
    compiler().precompile_module(guest).unwrap()
}

fn compiler() -> hirsel_core_contained::wasmtime::Engine {
    use hirsel_core_layout::Target;
    let triple = match (std::env::consts::ARCH, std::env::consts::OS) {
        ("x86_64", "linux") => Target::X86_64Linux,
        ("aarch64", "linux") => Target::Aarch64Linux,
        ("aarch64", "macos") => Target::Aarch64Darwin,
        _ => unreachable!(),
    }
    .triple();
    // SAFETY: only the host baseline ISA is used.
    unsafe { hirsel_core_contained::compile::engine(triple, []) }.unwrap()
}

fn publish(bytes: &[u8]) -> *const u8 {
    const ALIGN: usize = 65536;
    // SAFETY: reserve enough space to align the artifact, then keep the RX
    // mapping for the process lifetime like a linked executable segment.
    unsafe {
        let base = libc::mmap(
            ptr::null_mut(),
            bytes.len() + ALIGN,
            libc::PROT_NONE,
            libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
            -1,
            0,
        );
        assert_ne!(base, libc::MAP_FAILED);
        let at = base.cast::<u8>().map_addr(|n| n.next_multiple_of(ALIGN));
        assert_eq!(
            libc::mprotect(at.cast(), bytes.len(), libc::PROT_READ | libc::PROT_WRITE),
            0
        );
        ptr::copy_nonoverlapping(bytes.as_ptr(), at, bytes.len());
        assert_eq!(
            libc::mprotect(at.cast(), bytes.len(), libc::PROT_READ | libc::PROT_EXEC),
            0
        );
        at
    }
}

fn with_run(f: impl FnMut(*mut Context, &Run)) {
    traced(f);
}

fn traced(mut f: impl FnMut(*mut Context, &Run)) -> Vec<tasks::Event> {
    let run = foreign::Plan::new(false, &[], Default::default())
        .unwrap()
        .start()
        .unwrap();
    root(|ctx| unsafe {
        (*ctx).foreign = (&raw const run).cast();
        f(ctx, &run);
        foreign::contained::end_task(ctx);
        (*ctx).foreign = ptr::null();
    })
}

fn descriptor(module: &ModuleV4, name: &'static [u8]) -> Call {
    Call {
        module: &module.base,
        name: name.as_ptr(),
        name_len: name.len(),
        parameters: ptr::null(),
        types: ptr::null(),
        count: 0,
        new_kind: ptr::null(),
        result: abi::CONTAINED_RESULT_I32,
        release: false,
    }
}

#[test]
fn same_kind_same_address_wrong_instance_refuses_before_guest_entry() {
    let module = published(&counter(1), v4::MODE_OWNED);
    with_run(|ctx, run| unsafe {
        let ((sx, x), (sy, y)) = (make(ctx, module), make(ctx, module));
        assert_eq!((sx, sy), (0, 0));
        let make = producer(module);
        let param = Parameter {
            kind: make.new_kind,
            dir: false,
        };
        let mut take = descriptor(module, b"take");
        take.parameters = &param;
        take.types = [abi::CONTAINED_ARG_HANDLE, 0].as_ptr();
        take.count = 1;
        let (sx, hx) = enter(ctx, &make, Some(&x), 0);
        let (sy, hy) = enter(ctx, &make, Some(&y), 0);
        assert_eq!((sx, sy), (0, 0));
        assert_ne!(hx, hy);
        assert_eq!(enter(ctx, &take, Some(&y), hx), (1, u64::MAX));
        assert_eq!(cause(ctx), b"foreign handle of another instance");
        assert_eq!(enter(ctx, &take, Some(&y), hy), (0, 1));
        assert_eq!(enter(ctx, &take, Some(&x), hx), (0, 1));
        take.release = true;
        release(ctx, &take, hx, x);
        assert!(run.handles.owner(hx).is_none());
        assert_eq!(run.handles.owner(hy).unwrap().1, y);
        assert_eq!(
            enter(ctx, &descriptor(module, b"next"), Some(&x), 0),
            (0, 3)
        );
    });
}

fn module_v4(code: &[u8], mode: u8, rows: &'static [super::Row], area: &'static [u8]) -> ModuleV4 {
    ModuleV4 {
        base: Module {
            artifact: publish(code),
            len: code.len(),
            loan_area: if area.is_empty() {
                ptr::null()
            } else {
                area.as_ptr()
            },
            loan_area_len: area.len(),
            operations: &hirsel_core_contained_ops_named_v4,
        },
        imports: if rows.is_empty() {
            ptr::null()
        } else {
            rows.as_ptr()
        },
        import_count: rows.len(),
        mode,
        reserved: [0; 7],
        memory: b"memory".as_ptr(),
        memory_len: 6,
        initialize: b"_initialize".as_ptr(),
        initialize_len: 11,
    }
}

fn published(code: &[u8], mode: u8) -> &'static ModuleV4 {
    Box::leak(Box::new(module_v4(code, mode, &[], &[])))
}

fn callback_module(code: &[u8], mode: u8, row: super::Row) -> &'static ModuleV4 {
    let rows = Box::leak(Box::new([row]));
    Box::leak(Box::new(module_v4(code, mode, rows, b"area")))
}

unsafe fn enter(
    ctx: *mut Context,
    export: &Call,
    instance: Option<&InstanceKey>,
    arg: u64,
) -> (u8, u64) {
    let mut result = u64::MAX;
    let mut args = [arg, 0];
    let instance = instance.map_or(ptr::null(), ptr::from_ref);
    let status = unsafe {
        hirsel_core_contained_call_v4(
            ctx,
            export,
            ptr::null_mut(),
            instance,
            &raw mut args,
            &raw mut result,
            73,
        )
    };
    (status, result)
}

unsafe fn make(ctx: *mut Context, module: &ModuleV4) -> (u8, InstanceKey) {
    let mut key = InstanceKey::default();
    let status =
        unsafe { hirsel_core_contained_instantiate_v4(ctx, &module.base, &raw mut key, 73) };
    (status, key)
}

unsafe fn close(ctx: *mut Context, module: &ModuleV4, key: InstanceKey) -> u8 {
    unsafe { hirsel_core_contained_drop_v4(ctx, &module.base, &key, 73) }
}

unsafe fn cause(ctx: *mut Context) -> Vec<u8> {
    unsafe {
        let cell = (*ctx).causes.take_first().unwrap();
        let message = cell.cause().message().unwrap();
        let text = std::slice::from_raw_parts(message.data, message.len as usize).to_vec();
        (*ctx).primary = Some(cell);
        text
    }
}

fn producer(module: &ModuleV4) -> Call {
    let kind = &*Box::leak(Box::new(Kind {
        release: hirsel_core_contained_thunk,
        waits: false,
        interface: 0,
        contained: ptr::null(),
    }));
    let mut make = descriptor(module, b"make");
    make.new_kind = kind;
    make.result = abi::CONTAINED_RESULT_NEW;
    make
}

#[test]
fn owned_instances_keep_their_state_until_explicitly_dropped() {
    let module = published(&counter(1), v4::MODE_OWNED);
    with_run(|ctx, run| unsafe {
        let before = (*ctx).available();
        let ((sx, x), (sy, y)) = (make(ctx, module), make(ctx, module));
        assert_eq!((sx, sy), (0, 0));
        assert_eq!(x.generation, y.generation);
        assert_ne!(x.id, y.id);
        assert_eq!(before - (*ctx).available(), 2 * 65536);
        let next = &descriptor(module, b"next");
        let step = |key| enter(ctx, next, Some(&key), 0);
        assert_eq!([step(x), step(x), step(y)], [(0, 1), (0, 2), (0, 1)]);
        let (status, handle) = enter(ctx, &producer(module), Some(&x), 0);
        assert_eq!(status, 0);
        assert_eq!(run.handles.owner(handle).unwrap().1, x);
        assert_eq!(close(ctx, module, x), 0);
        assert!(run.handles.owner(handle).is_none());
        assert_eq!(before - (*ctx).available(), 65536);
        assert_eq!(step(x), (1, u64::MAX));
        assert_eq!(cause(ctx), b"foreign instance discarded");
        let stale = InstanceKey {
            generation: y.generation + 1,
            ..y
        };
        assert_eq!(step(stale), (1, u64::MAX));
        assert_eq!(cause(ctx), b"foreign instance discarded");
        assert_eq!(step(y), (0, 2));
        assert_eq!([close(ctx, module, y), close(ctx, module, y)], [0, 0]);
        assert_eq!((*ctx).available(), before);
        assert!((*ctx).causes.is_empty());
    });
}

#[test]
fn task_and_per_call_modes_enter_without_a_key() {
    let task = published(&counter(1), v4::MODE_TASK);
    let fresh = published(&counter(1), v4::MODE_PER_CALL);
    with_run(|ctx, _| unsafe {
        let before = (*ctx).available();
        let (t, f) = (&descriptor(task, b"next"), &descriptor(fresh, b"next"));
        assert_eq!(
            [enter(ctx, t, None, 0), enter(ctx, t, None, 0)],
            [(0, 1), (0, 2)]
        );
        assert_eq!(before - (*ctx).available(), 65536);
        assert_eq!(
            [enter(ctx, f, None, 0), enter(ctx, f, None, 0)],
            [(0, 1), (0, 1)]
        );
        assert_eq!(before - (*ctx).available(), 65536);
        assert_eq!(enter(ctx, &producer(fresh), None, 0), (1, u64::MAX));
        assert_eq!(cause(ctx), b"contained handle requires an owned instance");
        assert_eq!(before - (*ctx).available(), 65536);
        assert!((*ctx).causes.is_empty());
    });
}

#[test]
fn a_selection_outside_its_module_mode_refuses_and_changes_nothing() {
    let owned = published(&counter(1), v4::MODE_OWNED);
    let other = published(&counter(7), v4::MODE_OWNED);
    let task = published(&counter(1), v4::MODE_TASK);
    let fresh = published(&counter(1), v4::MODE_PER_CALL);
    let unknown = published(&counter(1), 3);
    const MISMATCH: &[u8] = b"contained instance mode mismatch";
    with_run(|ctx, _| unsafe {
        let (_, x) = make(ctx, owned);
        let before = (*ctx).available();
        for (module, key) in [
            (owned, None),
            (task, Some(&x)),
            (fresh, Some(&x)),
            (unknown, None),
            (unknown, Some(&x)),
        ] {
            assert_eq!(
                enter(ctx, &descriptor(module, b"next"), key, 0),
                (1, u64::MAX)
            );
            assert_eq!(cause(ctx), MISMATCH);
        }
        for module in [task, fresh, unknown] {
            assert_eq!(make(ctx, module), (1, InstanceKey::default()));
            assert_eq!(cause(ctx), MISMATCH);
        }
        for module in [other, task] {
            assert_eq!(close(ctx, module, x), 1);
            assert_eq!(cause(ctx), MISMATCH);
        }
        let foreign_key = enter(ctx, &descriptor(other, b"next"), Some(&x), 0);
        assert_eq!(foreign_key, (1, u64::MAX));
        assert_eq!(cause(ctx), b"foreign instance discarded");
        assert_eq!((*ctx).available(), before);
        assert_eq!(enter(ctx, &descriptor(owned, b"next"), Some(&x), 0), (0, 1));
        assert_eq!(close(ctx, owned, x), 0);
        assert!((*ctx).causes.is_empty());
    });
}

/// `fill(n, loan)` marks the loan, calls `env.tick` n times, then returns its
/// instance's call count.
const TICKS: &[u8] = b"\x00asm\x01\x00\x00\x00\
    \x01\x0d\x02\x60\x01\x7f\x01\x7f\x60\x03\x7f\x7f\x7f\x01\x7f\
    \x02\x0c\x01\x03env\x04tick\x00\x00\
    \x03\x03\x02\x00\x01\
    \x05\x03\x01\x00\x01\
    \x06\x06\x01\x7f\x01\x41\x00\x0b\
    \x07\x18\x03\x06memory\x02\x00\x04area\x00\x01\x04fill\x00\x02\
    \x0a\x34\x02\x05\x00\x41\x80\x08\x0b\
    \x2c\x00\x20\x01\x41\xaa\x01\x3a\x00\x00\x02\x40\x03\x40\x20\x00\x45\x0d\x01\
    \x20\x00\x10\x00\x1a\x20\x00\x41\x01\x6b\x21\x00\x0c\x00\x0b\x0b\
    \x23\x00\x41\x01\x6a\x24\x00\x23\x00\x0b";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Asked {
    BeforeEntry,
    AfterCallback,
    AfterRequest,
    InsideCallback,
    Shielded,
    AfterFailure,
}

thread_local! {
    static ASKED: std::cell::Cell<Option<Asked>> = const { std::cell::Cell::new(None) };
    static TICKED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

unsafe extern "C" fn tick(
    ctx: *mut Context,
    _: *mut std::ffi::c_void,
    _: *mut std::ffi::c_void,
    words: *mut u64,
    out: *mut u64,
    _: u64,
) -> u8 {
    TICKED.set(TICKED.get() + 1);
    // SAFETY: the engine lends one lane word and the result word.
    unsafe {
        match ASKED.get() {
            Some(Asked::AfterCallback | Asked::Shielded) => {
                (*ctx).cancel_requested.store(true, Ordering::Release)
            }
            Some(Asked::AfterRequest) => {
                (*ctx).cancel_requested.store(true, Ordering::Release);
                out.write(v4::exit_word(7));
                return v4::TYPED_BOUNDARY_STOP;
            }
            Some(Asked::InsideCallback) => {
                (*ctx).cancel_requested.store(true, Ordering::Release);
                if !steps::take_many(ctx, 4096, 91) {
                    return 1;
                }
            }
            Some(Asked::AfterFailure) => {
                (*ctx).cancel_requested.store(true, Ordering::Release);
                foreign::fail(ctx, 92, b"tick failed");
                return 1;
            }
            _ => {}
        }
        out.write(words.read());
    }
    v4::OK
}

fn ticks(code: &[u8], mode: u8, requesting: u8) -> &'static ModuleV4 {
    callback_module(
        code,
        mode,
        super::Row {
            namespace: b"env".as_ptr(),
            namespace_len: 3,
            field: b"tick".as_ptr(),
            field_len: 4,
            lanes: [v4::LANE_I32].as_ptr(),
            param_count: 1,
            result: v4::LANE_I32,
            requesting,
            reserved: [0; 6],
            invoke: tick,
        },
    )
}

fn loan_call(module: &ModuleV4, name: &'static [u8], types: &'static [u8; 4], result: u8) -> Call {
    let parameters = Box::leak(Box::new(
        [const {
            Parameter {
                kind: ptr::null(),
                dir: false,
            }
        }; 2],
    ));
    Call {
        parameters: parameters.as_ptr(),
        types: types.as_ptr(),
        count: 2,
        result,
        ..descriptor(module, name)
    }
}

unsafe fn enter_with_loan(
    ctx: *mut Context,
    call: &Call,
    state: *mut std::ffi::c_void,
    arg: u64,
    loan: &mut [u8; 4],
) -> (u8, u64) {
    let mut args = [[arg, 0], [loan.as_mut_ptr() as u64, 4]];
    let mut result = u64::MAX;
    // SAFETY: the two argument rows and exclusive destinations span this call.
    let status = unsafe {
        hirsel_core_contained_call_v4(
            ctx,
            call,
            state,
            ptr::null(),
            args.as_mut_ptr(),
            &mut result,
            73,
        )
    };
    (status, result)
}

#[test]
fn cancellation_at_the_entry_ends_the_call_once_without_copy_back() {
    use hirsel_rt_kernel::cause;
    static TYPES: [u8; 4] = [
        abi::CONTAINED_ARG_U32,
        0,
        abi::CONTAINED_ARG_MUT,
        abi::CONTAINED_ARG_U8,
    ];
    let module = ticks(&compile(TICKS), v4::MODE_TASK, 1);
    let fill = &loan_call(module, b"fill", &TYPES, abi::CONTAINED_RESULT_I32);
    for asked in [
        Asked::BeforeEntry,
        Asked::AfterCallback,
        Asked::AfterRequest,
        Asked::InsideCallback,
        Asked::Shielded,
        Asked::AfterFailure,
    ] {
        with_run(|ctx, _| unsafe {
            let enter =
                move |n, loan: &mut [u8; 4]| enter_with_loan(ctx, fill, ptr::null_mut(), n, loan);
            let causes = move || {
                let found = (*ctx)
                    .causes
                    .iter()
                    .map(|c| (c.kind(), c.site))
                    .collect::<Vec<_>>();
                if let Some(cell) = (*ctx).causes.take_first() {
                    (*ctx).primary = Some(cell);
                }
                found
            };
            let mut loan = [1, 2, 3, 4];
            assert_eq!(enter(1, &mut loan), (0, 1));
            assert_eq!(loan, [0xaa, 2, 3, 4]);
            let before = (*ctx).available();
            let mut loan = [1, 2, 3, 4];
            TICKED.set(0);
            ASKED.set(Some(asked));
            match asked {
                Asked::BeforeEntry => (*ctx).cancel_requested.store(true, Ordering::Release),
                Asked::Shielded => (*ctx).cancel_shield = 1,
                _ => {}
            }
            let (status, value) = enter(3, &mut loan);
            ASKED.set(None);
            if status == 1 {
                assert_eq!(value, u64::MAX);
            }
            let observed = (status, loan, TICKED.get());
            let pending = (*ctx).cancel_requested.load(Ordering::Acquire);
            let refunded = (*ctx).available() - before;
            let (expected, site, next) = match asked {
                Asked::BeforeEntry => ((1, [1, 2, 3, 4], 0), Some(73), 2),
                Asked::AfterCallback | Asked::AfterRequest => ((1, [1, 2, 3, 4], 1), Some(73), 1),
                Asked::InsideCallback => ((1, [1, 2, 3, 4], 1), Some(91), 1),
                Asked::Shielded => ((0, [0xaa, 2, 3, 4], 3), None, 3),
                Asked::AfterFailure => ((1, [1, 2, 3, 4], 1), None, 1),
            };
            assert_eq!(observed, expected, "{asked:?}");
            assert_eq!(refunded, if next == 1 { 65536 } else { 0 }, "{asked:?}");
            match asked {
                Asked::Shielded => {
                    assert_eq!(value, 2);
                    assert!(pending && causes().is_empty());
                    (*ctx).cancel_shield = 0;
                    assert!(!steps::contained_checkpoint(ctx, 93));
                    assert_eq!(causes(), [(cause::CANCELLED, 93)]);
                }
                Asked::AfterFailure => {
                    assert!(pending);
                    assert_eq!(causes(), [(cause::FAIL, 92)]);
                    (*ctx).cancel_requested.store(false, Ordering::Release);
                }
                _ => {
                    assert!(!pending);
                    assert_eq!(causes(), [(cause::CANCELLED, site.unwrap())]);
                }
            }
            assert_eq!(enter(0, &mut loan), (0, next), "{asked:?}");
        });
    }
}

/// `push(x, loan)` writes `0xaa` into `loan[0]`, calls `env.step(x)` and stores
/// the result in global 0 (initial 50); `read()` returns global 0.
const HOST_STATE_GUEST: &[u8] = b"\x00asm\x01\x00\x00\x00\
    \x01\x16\x04\x60\x01\x7e\x01\x7e\x60\x01\x7f\x01\x7f\x60\x03\x7e\x7f\x7f\x01\x7e\x60\x00\x01\x7e\
    \x02\x0c\x01\x03env\x04step\x00\x00\
    \x03\x04\x03\x01\x02\x03\
    \x05\x03\x01\x00\x01\
    \x06\x06\x01\x7e\x01\x42\x32\x0b\
    \x07\x1f\x04\x06memory\x02\x00\x04area\x00\x01\x04push\x00\x02\x04read\x00\x03\
    \x0a\x1f\x03\x05\x00\x41\x80\x08\x0b\
    \x12\x00\x20\x01\x41\xaa\x01\x3a\x00\x00\x20\x00\x10\x00\x24\x00\x23\x00\x0b\
    \x04\x00\x23\x00\x0b";

#[repr(C)]
#[derive(Debug, Default, Eq, PartialEq)]
struct HostTally {
    total: u64,
    calls: u64,
}

const STEP_TRAP_FLAG: u64 = 1 << 63;
const STEP_EXIT_FLAG: u64 = 1 << 62;

unsafe extern "C" fn stateful_step(
    _: *mut Context,
    state: *mut std::ffi::c_void,
    _: *mut std::ffi::c_void,
    words: *mut u64,
    out: *mut u64,
    _: u64,
) -> u8 {
    // SAFETY: the engine lends one lane word and the result word; when non-null,
    // `state` is the caller's exclusively borrowed `HostTally` for this call.
    unsafe {
        let word = words.read();
        let delta = if word & STEP_EXIT_FLAG != 0 {
            word & 255
        } else {
            word & !STEP_TRAP_FLAG
        };
        let reply = if let Some(tally) = state.cast::<HostTally>().as_mut() {
            tally.total = tally.total.wrapping_add(delta);
            tally.calls += 1;
            tally.total
        } else {
            delta.wrapping_add(1000)
        };
        if word & STEP_TRAP_FLAG != 0 {
            out.write(u64::from(v4::REQUESTED_TRAP));
            return v4::TYPED_BOUNDARY_STOP;
        }
        if word & STEP_EXIT_FLAG != 0 {
            out.write(v4::exit_word((word >> 8) as u32));
            return v4::TYPED_BOUNDARY_STOP;
        }
        out.write(reply);
    }
    v4::OK
}

fn stateful_guest(bytes: &[u8]) -> (&'static ModuleV4, Call) {
    guest_with_step(bytes, stateful_step)
}

fn guest_with_step(bytes: &[u8], invoke: super::Wrapper) -> (&'static ModuleV4, Call) {
    let module = callback_module(
        &compile(bytes),
        v4::MODE_TASK,
        super::Row {
            namespace: b"env".as_ptr(),
            namespace_len: 3,
            field: b"step".as_ptr(),
            field_len: 4,
            lanes: [v4::LANE_U64].as_ptr(),
            param_count: 1,
            result: v4::LANE_U64,
            requesting: 1,
            reserved: [0; 6],
            invoke,
        },
    );
    static PUSH_TYPES: [u8; 4] = [
        abi::CONTAINED_ARG_I64,
        0,
        abi::CONTAINED_ARG_MUT,
        abi::CONTAINED_ARG_U8,
    ];
    let push = loan_call(module, b"push", &PUSH_TYPES, abi::CONTAINED_RESULT_I64);
    (module, push)
}

#[test]
fn host_state_lending_mutates_across_trap_resets_per_call_and_preserves_null_path() {
    let (module, push) = stateful_guest(HOST_STATE_GUEST);
    let read = &Call {
        result: abi::CONTAINED_RESULT_I64,
        ..descriptor(module, b"read")
    };
    with_run(|ctx, _| unsafe {
        let call_push =
            |arg, loan: &mut [u8; 4], state| enter_with_loan(ctx, &push, state, arg, loan);
        let call_read = move || enter(ctx, read, None, 0);

        // 1. Stateful calls mutate caller state directly and copy back separate mutable loans.
        let mut tally_a = Box::new(HostTally::default());
        let mut loan = [1, 2, 3, 4];
        assert_eq!(call_push(5, &mut loan, (&raw mut *tally_a).cast()), (0, 5));
        assert_eq!(loan, [0xaa, 2, 3, 4]);
        let mut loan = [1, 2, 3, 4];
        assert_eq!(call_push(7, &mut loan, (&raw mut *tally_a).cast()), (0, 12));
        assert_eq!(loan, [0xaa, 2, 3, 4]);
        assert_eq!(
            *tally_a,
            HostTally {
                total: 12,
                calls: 2,
            }
        );
        assert_eq!(call_read(), (0, 12));

        // 2. Real non-zero pre-trap mutation (+9) survives instance discard and refund,
        //    while separate mutable loan copy-back does NOT happen and the next instance is fresh.
        let while_live = (*ctx).available();
        let mut loan = [1, 2, 3, 4];
        assert_eq!(
            call_push(STEP_TRAP_FLAG | 9, &mut loan, (&raw mut *tally_a).cast()),
            (2, 10)
        );
        assert!((*ctx).causes.is_empty());
        assert_eq!(
            *tally_a,
            HostTally {
                total: 21,
                calls: 3,
            }
        );
        assert_eq!(loan, [1, 2, 3, 4]);
        assert_eq!((*ctx).available() - while_live, 65536);
        assert_eq!(call_read(), (0, 50));

        // 3. Drop tally_a and lend a fresh per-call state: no retained stale pointer.
        drop(tally_a);
        let mut tally_b = HostTally {
            total: 100,
            calls: 0,
        };
        let mut loan = [1, 2, 3, 4];
        assert_eq!(call_push(4, &mut loan, (&raw mut tally_b).cast()), (0, 104));
        assert_eq!(loan, [0xaa, 2, 3, 4]);
        assert_eq!(
            tally_b,
            HostTally {
                total: 104,
                calls: 1,
            }
        );

        // 4. Null state preserves the unchanged stateless path (normal and trapping).
        let mut loan = [1, 2, 3, 4];
        assert_eq!(call_push(42, &mut loan, ptr::null_mut()), (0, 1042));
        assert_eq!(loan, [0xaa, 2, 3, 4]);
        assert_eq!(
            tally_b,
            HostTally {
                total: 104,
                calls: 1,
            }
        );
        assert_eq!(call_read(), (0, 1042));
        let mut loan = [1, 2, 3, 4];
        assert_eq!(
            call_push(STEP_TRAP_FLAG | 3, &mut loan, ptr::null_mut()),
            (2, 10)
        );
        assert!((*ctx).causes.is_empty());
        assert_eq!(loan, [1, 2, 3, 4]);
        assert_eq!(call_read(), (0, 50));
        assert!((*ctx).causes.is_empty());
    });
}

#[path = "outcomes.rs"]
mod outcomes;

#[path = "guest_tests.rs"]
mod guest_tests;

#[path = "boundary_tests.rs"]
mod boundary_tests;

#[path = "pinned_tests.rs"]
mod pinned_tests;
