#[inline(always)]
fn panic_inline() {
    if std::hint::black_box(true) {
        panic!("offline symbolization fixture");
    }
}

fn main() {
    assert_eq!(CALLS.swap(2, Relaxed), u8::from(cfg!(runtime_prof)));
    panic_inline();
    std::hint::black_box(42);
}

use std::ffi::c_void;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

static CALLS: AtomicU8 = AtomicU8::new(0);

type Callback = unsafe extern "C" fn(*mut c_void, usize, *mut c_void) -> i32;

#[unsafe(no_mangle)]
unsafe extern "C" fn __wrap_dl_iterate_phdr(callback: Callback, data: *mut c_void) -> i32 {
    unsafe extern "C" {
        fn __real_dl_iterate_phdr(callback: Callback, data: *mut c_void) -> i32;
    }
    if CALLS.fetch_add(1, Relaxed) != 0 {
        std::process::abort();
    }
    // SAFETY: forward the original loader call unchanged.
    unsafe { __real_dl_iterate_phdr(callback, data) }
}
