/// # Safety
/// In a task of a language unit.
pub unsafe fn hook() {
    // SAFETY: by the contract.
    unsafe { super::unit().ctx.hook() }
}
/// # Safety
/// As `hook`.
pub unsafe fn unhook() {
    // SAFETY: by the contract.
    unsafe { super::unit().ctx.unhook() }
}
/// # Safety
/// As `hook`.
pub unsafe fn reach_oldest() -> bool {
    // SAFETY: by the contract.
    unsafe { super::unit().ctx.reach_oldest() }
}
/// The scheduler's pump of the unit (`capture_wakes`), between events.
/// # Safety
/// As `hook`, between operations of the task.
pub unsafe fn pump() {
    // SAFETY: by the contract; no operation of the unit is under way.
    unsafe { super::unit().pump_ready(None) }
}
