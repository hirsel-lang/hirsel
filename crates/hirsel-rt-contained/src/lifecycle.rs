use super::{Module, ModuleV3};
use crate::{proof::root, *};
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
        assert!(bytes.len() <= LEN);
        let at = self.base.map_addr(|n| n.next_multiple_of(65536));
        // SAFETY: no image has a live code pin. Publish only trusted precompiler output.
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
            let pin = CodePin::from_raw(Arc::into_raw(self.held.clone()).cast(), unpin);
            runtime
                .prepare(std::slice::from_raw_parts(at, bytes.len()), module, pin)
                .unwrap()
        }
    }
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
            Some(target),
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
