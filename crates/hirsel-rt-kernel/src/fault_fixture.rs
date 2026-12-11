//! Observation and task cancellation at native runtime operation boundaries.
use crate::{Context, tasks::TaskHandle};
use std::sync::OnceLock;

#[repr(u8)]
#[derive(Clone, Copy)]
pub enum Point {
    TaskSpawned,
    HelperSpawned,
    BeforeChannelSend,
    BeforeChannelReceive,
    BeforeJoin,
    AfterConnSend,
    BeforeHostOp,
    BeforeHostAt,
    BeforeHostStat,
    BeforeHostRename,
    AfterChannelSend,
    AfterChannelReceive,
    TaskCancel,
    BeforeConnSend,
    BeforeConnReceive,
    AfterConnReceive,
    BeforeCheckCancel,
    AfterCheckCancel,
}

type Callback = unsafe extern "C" fn(Point, *mut Context, *mut TaskHandle, u8);
static CALLBACK: OnceLock<Callback> = OnceLock::new();

/// Bind the statically linked provider during private fixture startup.
#[unsafe(no_mangle)]
pub extern "C" fn hirsel_fault_law_task_points(callback: Callback) -> bool {
    CALLBACK.set(callback).is_ok()
}

/// # Safety
/// The runtime pins the context and, where present, the task for this point.
pub unsafe fn hit(point: Point, context: *mut Context, task: *mut TaskHandle, detail: u8) {
    if let Some(callback) = CALLBACK.get() {
        // SAFETY: this operation owns the context and task for the callback.
        unsafe { callback(point, context, task, detail) }
    }
}

/// The task running a scripted provider's inline issue or delivery callback.
#[unsafe(no_mangle)]
pub extern "C" fn hirsel_fault_law_current_context() -> *mut Context {
    crate::tasks::current_context()
}

#[repr(u8)]
#[derive(Clone, Copy)]
pub enum Site {
    Spawn,
    Channel,
    Finalizer,
}

type SiteCallback = extern "C" fn(Site, u64, bool);
static SITE_CALLBACK: OnceLock<SiteCallback> = OnceLock::new();

#[unsafe(no_mangle)]
pub extern "C" fn hirsel_fault_law_site_points(callback: SiteCallback) -> bool {
    SITE_CALLBACK.set(callback).is_ok()
}

pub(crate) fn at_site(point: Site, site: u64, entering: bool) {
    if let Some(callback) = SITE_CALLBACK.get() {
        callback(point, site, entering);
    }
}
