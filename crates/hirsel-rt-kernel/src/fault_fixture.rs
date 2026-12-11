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
