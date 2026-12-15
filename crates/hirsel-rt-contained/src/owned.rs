//! FFI-13: making and dropping a task's owned instances.

use super::{
    End, InstanceKey, Instances, MODE_MISMATCH, ModuleV3, RunEngine, abi, driver, host,
    instantiate, report, unwrap_host,
};
use hirsel_rt_kernel::{
    Context,
    foreign::{self, Run},
};

/// Makes an owned instance of a static module whose mode is owned and writes
/// its key to `instance`. Zero on success; one with its cause recorded.
///
/// # Safety
/// As `hirsel_core_contained_call_v3`. `module` is a static v3 module and
/// `instance` is an exclusive destination, written only on success.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_contained_instantiate_v3(
    context: *mut Context,
    module: *const foreign::contained::Module,
    instance: *mut InstanceKey,
    site: u64,
) -> u8 {
    // SAFETY: as above.
    unsafe {
        hirsel_rt_kernel::process::deny_describe_capability(context);
        let module = &*module.cast::<ModuleV3>();
        if module.mode != abi::contained_v3::MODE_OWNED {
            foreign::fail(context, site, MODE_MISMATCH);
            return 1;
        }
        let _guard = match driver::Guard::enter(context, false, site) {
            Ok(guard) => guard,
            Err(End::Boundary(text)) => {
                foreign::fail(context, site, text);
                return 1;
            }
            Err(_) => return 1,
        };
        let image = unwrap_host(host(site, || RunEngine::of(context).pinned(module)));
        let key = image.instance();
        match instantiate(context, module, image, key, std::ptr::null_mut(), site) {
            Ok(()) => {
                instance.write(key);
                0
            }
            Err(stop) => report(context, stop, site, false),
        }
    }
}

/// Drops an owned instance of `module` after its owner's finalizers. Its
/// memory is refunded and its live handles are consumed with no release
/// (FFI-13). A discarded instance is already gone. Zero when the instance is
/// gone; one with its cause recorded when it belongs to another module or a
/// contained call is running on the task.
///
/// # Safety
/// As `hirsel_core_contained_instantiate_v3`; `instance` is readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_contained_drop_v3(
    context: *mut Context,
    module: *const foreign::contained::Module,
    instance: *const InstanceKey,
    site: u64,
) -> u8 {
    // SAFETY: as above.
    unsafe {
        let module = &*module.cast::<ModuleV3>();
        let key = *instance;
        if (*context).contained_active {
            foreign::fail(context, site, b"contained trap: reentrant guest call");
            return 1;
        }
        let run = &*(*context).foreign.cast::<Run>();
        let instances = Instances::of(&mut *context, module);
        let owned = module.mode == abi::contained_v3::MODE_OWNED;
        match instances.live.get(&key) {
            None if owned => 0,
            Some(live) if owned && std::ptr::eq(live.module, module) => {
                instances.close(key, run);
                0
            }
            _ => {
                foreign::fail(context, site, MODE_MISMATCH);
                1
            }
        }
    }
}
