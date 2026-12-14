use super::{Module, ModuleV3};
use crate::owned::{hirsel_core_contained_drop_v3, hirsel_core_contained_instantiate_v3};
use crate::{proof::root, *};
use hirsel_core_layout::abi_layout::contained_v3 as v3;
use hirsel_rt_kernel::provider::{Outcome, Provider, Request, Step, Wait};
use hirsel_rt_kernel::{
    code::CodePin,
    foreign::{Kind, Parameter},
};
use std::{ptr, sync::atomic::AtomicBool};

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
unsafe fn hirsel_rt_provider_issue_parked(_: &Provider, _: *mut Request, _: u64) -> Step {
    panic!("unexpected parked provider issue")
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
    use hirsel_core_layout::Target;
    let triple = match (std::env::consts::ARCH, std::env::consts::OS) {
        ("x86_64", "linux") => Target::X86_64Linux,
        ("aarch64", "linux") => Target::Aarch64Linux,
        ("aarch64", "macos") => Target::Aarch64Darwin,
        _ => unreachable!(),
    }
    .triple();
    // SAFETY: only the host baseline ISA is used.
    unsafe { hirsel_core_contained::compile::engine(triple, []) }
        .unwrap()
        .precompile_module(guest)
        .unwrap()
}

const LEN: usize = 1 << 20;
struct Slab {
    base: *mut u8,
    held: Arc<AtomicBool>,
}

impl Slab {
    fn new() -> Self {
        // SAFETY: reserve enough space to align the artifact to 64 KiB.
        let base = unsafe {
            libc::mmap(
                ptr::null_mut(),
                LEN * 2,
                libc::PROT_NONE,
                libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
                -1,
                0,
            )
        };
        assert_ne!(base, libc::MAP_FAILED);
        Self {
            base: base.cast(),
            held: Arc::default(),
        }
    }

    unsafe fn install(&self, runtime: &RunEngine, module: &ModuleV3, bytes: &[u8]) -> Image {
        unsafe fn unpin(data: *const ()) {
            // SAFETY: this pin owns one Arc count.
            let held = unsafe { Arc::from_raw(data.cast::<AtomicBool>()) };
            assert!(held.swap(false, Ordering::SeqCst));
        }
        assert!(!self.held.swap(true, Ordering::SeqCst));
        // SAFETY: no image has a live code pin. Publish only trusted precompiler output.
        unsafe {
            let at = publish(self.base, bytes);
            let pin = CodePin::from_raw(Arc::into_raw(self.held.clone()).cast(), unpin);
            runtime
                .prepare(std::slice::from_raw_parts(at, bytes.len()), module, pin)
                .unwrap()
        }
    }
}

/// # Safety
/// `base` reserves `2 * LEN` bytes that no live code pin covers.
unsafe fn publish(base: *mut u8, bytes: &[u8]) -> *mut u8 {
    assert!(bytes.len() <= LEN);
    let at = base.map_addr(|n| n.next_multiple_of(65536));
    // SAFETY: as above.
    unsafe {
        assert_eq!(
            libc::mprotect(at.cast(), LEN, libc::PROT_READ | libc::PROT_WRITE),
            0
        );
        ptr::copy_nonoverlapping(bytes.as_ptr(), at, bytes.len());
        assert_eq!(
            libc::mprotect(at.cast(), LEN, libc::PROT_READ | libc::PROT_EXEC),
            0
        );
    }
    at
}

impl Drop for Slab {
    fn drop(&mut self) {
        assert!(!self.held.load(Ordering::SeqCst));
        // SAFETY: all pins have been released.
        unsafe { libc::munmap(self.base.cast(), LEN * 2) };
    }
}

fn with_run(mut f: impl FnMut(*mut Context, &Run, &'static ModuleV3)) {
    let module = &*Box::leak(Box::new(ModuleV3 {
        base: Module {
            artifact: ptr::null(),
            len: 0,
            loan_area: ptr::null(),
            loan_area_len: 0,
            operations: &hirsel_core_contained_ops,
        },
        imports: ptr::null(),
        import_count: 0,
        mode: v3::MODE_TASK,
        reserved: [0; 7],
    }));
    let run = foreign::Plan::new(false, &[], Default::default())
        .unwrap()
        .start()
        .unwrap();
    root(|ctx| unsafe {
        (*ctx).foreign = (&raw const run).cast();
        f(ctx, &run, module);
        foreign::contained::end_task(ctx);
        (*ctx).foreign = ptr::null();
    });
}

fn descriptor(module: &ModuleV3, name: &'static [u8]) -> Call {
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

unsafe fn open(ctx: *mut Context, module: &ModuleV3, image: &Image) -> InstanceKey {
    let key = image.instance();
    unsafe {
        let _guard = driver::Guard::enter(ctx, false, 73).unwrap();
        assert!(instantiate(ctx, module, image, key, 73).is_ok());
    }
    key
}

unsafe fn invoke(ctx: *mut Context, export: &Call, target: Target<'_>, arg: u64) -> (u8, u64) {
    let mut result = u64::MAX;
    let mut args = [arg, 0];
    let status = unsafe {
        call(
            ctx,
            export,
            &raw mut args,
            &raw mut result,
            73,
            false,
            target,
        )
    };
    (status, result)
}

#[test]
fn interleaved_streams_pin_code_until_last_drop_and_reload_at_the_same_address() {
    let (a, b, c) = (counter(1), counter(7), counter(13));
    let (first, second) = (Slab::new(), Slab::new());
    with_run(|ctx, run, module| unsafe {
        let runtime = RunEngine::of(ctx);
        let before = (*ctx).available();
        let image = first.install(runtime, module, &a);
        let x = open(ctx, module, &image);
        let y = open(ctx, module, &image);
        assert_eq!(x.generation, y.generation);
        assert_ne!(x.id, y.id);
        let next = &descriptor(module, b"next");
        let step = move |key| invoke(ctx, next, Target::Owned(key), 0);
        assert_eq!([step(x), step(x), step(y)], [(0, 1), (0, 2), (0, 1)]);
        let replacement = second.install(runtime, module, &b);
        drop(image);
        let z = open(ctx, module, &replacement);
        assert_ne!(z.generation, x.generation);
        assert_eq!(before - (*ctx).available(), 3 * 65536);
        assert_eq!([step(z), step(y), step(x)], [(0, 7), (0, 2), (0, 3)]);
        Instances::of(&mut *ctx, module).close(x, run);
        assert_eq!(before - (*ctx).available(), 2 * 65536);
        assert!(first.held.load(Ordering::SeqCst));
        assert_eq!(step(y), (0, 3));
        Instances::of(&mut *ctx, module).close(y, run);
        assert_eq!(before - (*ctx).available(), 65536);
        let third = first.install(runtime, module, &c);
        for _ in 0..2 {
            assert_eq!(invoke(ctx, next, Target::Fresh(&third), 0), (0, 13));
            assert_eq!(before - (*ctx).available(), 65536);
        }
        assert_eq!(step(z), (0, 14));
        Instances::of(&mut *ctx, module).close(z, run);
        assert_eq!((*ctx).available(), before);
    });
}

#[test]
fn same_kind_same_address_wrong_instance_refuses_before_guest_entry() {
    let a = counter(1);
    let first = Slab::new();
    with_run(|ctx, run, module| unsafe {
        let image = first.install(RunEngine::of(ctx), module, &a);
        let x = open(ctx, module, &image);
        let y = open(ctx, module, &image);
        let kind = &*Box::leak(Box::new(Kind {
            release: hirsel_core_contained_thunk,
            waits: false,
            interface: 0,
            contained: ptr::null(),
        }));
        let param = Parameter { kind, dir: false };
        let mut make = descriptor(module, b"make");
        make.new_kind = kind;
        make.result = abi::CONTAINED_RESULT_NEW;
        let mut take = descriptor(module, b"take");
        take.parameters = &param;
        take.types = [abi::CONTAINED_ARG_HANDLE, 0].as_ptr();
        take.count = 1;
        let (sx, hx) = invoke(ctx, &make, Target::Owned(x), 0);
        let (sy, hy) = invoke(ctx, &make, Target::Owned(y), 0);
        assert_eq!((sx, sy), (0, 0));
        assert_ne!(hx, hy);
        assert_eq!(invoke(ctx, &take, Target::Owned(y), hx), (1, u64::MAX));
        let message = (*ctx).causes.iter().next().unwrap().message().unwrap();
        assert_eq!(
            std::slice::from_raw_parts(message.data, message.len as usize),
            b"foreign handle of another instance"
        );
        assert_eq!(invoke(ctx, &take, Target::Owned(y), hy), (0, 1));
        assert_eq!(invoke(ctx, &take, Target::Owned(x), hx), (0, 1));
        take.release = true;
        release(ctx, &take, hx, x);
        assert!(run.handles.owner(hx).is_none());
        assert_eq!(run.handles.owner(hy).unwrap().1, y);
        assert_eq!(
            invoke(ctx, &descriptor(module, b"next"), Target::Owned(x), 0),
            (0, 3)
        );
    });
}

/// A static module whose artifact the executable keeps mapped for the run.
fn published(guest: &[u8], mode: u8) -> &'static ModuleV3 {
    // SAFETY: the leaked reservation is never unmapped.
    let artifact = unsafe { publish(Slab::new().leak(), guest) };
    Box::leak(Box::new(ModuleV3 {
        base: Module {
            artifact,
            len: guest.len(),
            loan_area: ptr::null(),
            loan_area_len: 0,
            operations: &hirsel_core_contained_ops,
        },
        imports: ptr::null(),
        import_count: 0,
        mode,
        reserved: [0; 7],
    }))
}

impl Slab {
    fn leak(self) -> *mut u8 {
        std::mem::ManuallyDrop::new(self).base
    }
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
        hirsel_core_contained_call_v3(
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

unsafe fn make(ctx: *mut Context, module: &ModuleV3) -> (u8, InstanceKey) {
    let mut key = InstanceKey::default();
    let status =
        unsafe { hirsel_core_contained_instantiate_v3(ctx, &module.base, &raw mut key, 73) };
    (status, key)
}

unsafe fn close(ctx: *mut Context, module: &ModuleV3, key: InstanceKey) -> u8 {
    unsafe { hirsel_core_contained_drop_v3(ctx, &module.base, &key, 73) }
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

fn producer(module: &ModuleV3) -> Call {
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
    let module = published(&counter(1), v3::MODE_OWNED);
    with_run(|ctx, run, _| unsafe {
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
    let task = published(&counter(1), v3::MODE_TASK);
    let fresh = published(&counter(1), v3::MODE_PER_CALL);
    with_run(|ctx, _, _| unsafe {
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
    let owned = published(&counter(1), v3::MODE_OWNED);
    let other = published(&counter(7), v3::MODE_OWNED);
    let task = published(&counter(1), v3::MODE_TASK);
    let fresh = published(&counter(1), v3::MODE_PER_CALL);
    let unknown = published(&counter(1), 3);
    const MISMATCH: &[u8] = b"contained instance mode mismatch";
    with_run(|ctx, _, _| unsafe {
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
    v3::INVOKE_OK
}

#[test]
fn cancellation_at_the_entry_ends_the_call_once_without_copy_back() {
    use super::Row;
    use hirsel_rt_kernel::cause;
    let rows: &'static [Row; 1] = Box::leak(Box::new([Row {
        namespace: b"env".as_ptr(),
        namespace_len: 3,
        field: b"tick".as_ptr(),
        field_len: 4,
        lanes: [v3::LANE_I32].as_ptr(),
        param_count: 1,
        result: v3::LANE_I32,
        reserved: [0; 7],
        invoke: tick,
    }]));
    static TYPES: [u8; 4] = [
        abi::CONTAINED_ARG_U32,
        0,
        abi::CONTAINED_ARG_MUT,
        abi::CONTAINED_ARG_U8,
    ];
    let parameters: &'static [Parameter; 2] = Box::leak(Box::new([
        Parameter {
            kind: ptr::null(),
            dir: false,
        },
        Parameter {
            kind: ptr::null(),
            dir: false,
        },
    ]));
    let code = compile(TICKS);
    // SAFETY: the leaked reservation is never unmapped.
    let artifact = unsafe { publish(Slab::new().leak(), &code) };
    let module: &'static ModuleV3 = Box::leak(Box::new(ModuleV3 {
        base: Module {
            artifact,
            len: code.len(),
            loan_area: b"area".as_ptr(),
            loan_area_len: 4,
            operations: &hirsel_core_contained_ops,
        },
        imports: rows.as_ptr(),
        import_count: 1,
        mode: v3::MODE_TASK,
        reserved: [0; 7],
    }));
    let fill = &Call {
        module: &module.base,
        name: b"fill".as_ptr(),
        name_len: 4,
        parameters: parameters.as_ptr(),
        types: TYPES.as_ptr(),
        count: 2,
        new_kind: ptr::null(),
        result: abi::CONTAINED_RESULT_I32,
        release: false,
    };
    for asked in [
        Asked::BeforeEntry,
        Asked::AfterCallback,
        Asked::InsideCallback,
        Asked::Shielded,
        Asked::AfterFailure,
    ] {
        with_run(|ctx, _, _| unsafe {
            let enter = move |n: u64, loan: &mut [u8; 4]| {
                let mut args: [Argument; 2] = [[n, 0], [loan.as_mut_ptr() as u64, 4]];
                let mut result = u64::MAX;
                let status = hirsel_core_contained_call_v3(
                    ctx,
                    fill,
                    ptr::null_mut(),
                    ptr::null(),
                    args.as_mut_ptr(),
                    &raw mut result,
                    73,
                );
                (status, result)
            };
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
            let observed = (status, loan, TICKED.get());
            let pending = (*ctx).cancel_requested.load(Ordering::Acquire);
            let refunded = (*ctx).available() - before;
            let (expected, site, next) = match asked {
                Asked::BeforeEntry => ((1, [1, 2, 3, 4], 0), Some(73), 2),
                Asked::AfterCallback => ((1, [1, 2, 3, 4], 1), Some(73), 1),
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
