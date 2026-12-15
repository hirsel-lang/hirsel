//! FFI-13: making and dropping a task's owned instances.

use super::{
    End, InstanceKey, Instances, MODE_MISMATCH, ModuleV4, RunEngine, abi, driver, host,
    instantiate, report, unwrap_host,
};
use hirsel_rt_kernel::{
    Context,
    foreign::{self, Run},
};

/// Makes an owned instance of a static module whose mode is owned and writes
/// its key on success. A typed stop writes only the first word of `instance`.
///
/// # Safety
/// As `hirsel_core_contained_call_v4`. `module` is a static v4 module and
/// `instance` is an exclusive destination, unchanged on failure.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_contained_instantiate_v4(
    context: *mut Context,
    module: *const foreign::contained::Module,
    instance: *mut InstanceKey,
    site: u64,
) -> u8 {
    // SAFETY: as above.
    unsafe {
        hirsel_rt_kernel::process::deny_describe_capability(context);
        let policy = match super::allocator::policy(module) {
            Ok(p) => p,
            Err(stop) => return report(context, instance.cast(), stop, site, false),
        };
        let module = &*module.cast::<ModuleV4>();
        if module.mode != abi::contained_v4::MODE_OWNED {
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
        let image = unwrap_host(host(
            #[cfg(feature = "prof")]
            site,
            || RunEngine::of(context).pinned(module, policy),
        ));
        let key = image.instance();
        match instantiate(context, module, image, key, std::ptr::null_mut(), site) {
            Ok(()) => {
                instance.write(key);
                0
            }
            Err(stop) => report(context, instance.cast(), stop, site, false),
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
/// As `hirsel_core_contained_instantiate_v4`; `instance` is readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_contained_drop_v4(
    context: *mut Context,
    module: *const foreign::contained::Module,
    instance: *const InstanceKey,
    site: u64,
) -> u8 {
    // SAFETY: as above.
    unsafe {
        let module = &*module.cast::<ModuleV4>();
        let key = *instance;
        if (*context).contained_active {
            foreign::fail(context, site, b"contained trap: reentrant guest call");
            return 1;
        }
        let run = &*(*context).foreign.cast::<Run>();
        let instances = Instances::of(&mut *context, module);
        let owned = module.mode == abi::contained_v4::MODE_OWNED;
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

/// Resolve through the task's live table. A discarded key has no module
/// left to drop. The resource never carries a machine address.
pub(super) unsafe fn finalize(context: *mut Context, key: InstanceKey) {
    // SAFETY: the task pins its provider and all live descriptors through drop.
    unsafe {
        let module = (*context)
            .contained
            .as_ref()
            .and_then(|task| task.instances.downcast_ref::<Instances>())
            .and_then(|instances| instances.live.get(&key))
            .map(|live| live.module);
        if let Some(module) = module {
            hirsel_core_contained_drop_v4(context, module.cast(), &key, 0);
        }
    }
}

/// Move a newly instantiated key into a normal Hirsel resource block. If the
/// block cannot be admitted, no caller owns the instance, so close it here.
///
/// # Safety
/// The task owns the live key for this module and has not published it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_contained_own_v4(
    context: *mut Context,
    module: *const foreign::contained::Module,
    key: *const InstanceKey,
    site: u64,
) -> *mut InstanceKey {
    use hirsel_rt_kernel::causes;
    // SAFETY: the two u64 fields are the entire resource payload. The
    // generated finalizer needs no grant and the caller takes the sole owner.
    unsafe {
        match causes::resource_new(
            &*context,
            16,
            0,
            size_of::<InstanceKey>(),
            align_of::<InstanceKey>(),
        ) {
            Ok(block) => {
                let payload = block.cast::<InstanceKey>().as_ptr();
                payload.write(*key);
                payload
            }
            Err(capacity) => {
                hirsel_core_contained_drop_v4(context, module, key, site);
                causes::record_capacity(&mut *context, capacity, site);
                std::ptr::null_mut()
            }
        }
    }
}
