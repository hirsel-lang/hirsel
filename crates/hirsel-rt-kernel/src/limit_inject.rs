use crate::funding::AdmissionSite;
/// Count one emitted admission and consult the deterministic test injector.
/// This does not debit storage; the emitted path performs the usual balance test.
/// # Safety
/// Context is the current task and its local payer is exclusively borrowed.
#[cfg(any(feature = "testing", feature = "charge-observation"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_test_inline_admission(
    context: *const crate::Context,
    charge: u64,
    site: u64,
    emit_refusal: bool,
) -> bool {
    // SAFETY: the test object runs under the same task/payer discipline as alloc.
    let context = unsafe { &*context };
    let available = context.available();
    let injected = unsafe { context.current.payer() }.injected(
        AdmissionSite::Inline(site),
        Some(charge),
        available,
    );
    if injected && emit_refusal {
        let _ = crate::tasks::capacity_refused(charge, available);
    }
    injected
}

/// LLVM's probe returns whether the inline admission may proceed.
/// # Safety
/// Context is the running task's, borrowed for the probe.
#[cfg(any(feature = "charge-observation", feature = "testing"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_test_probe_admission(
    context: *const crate::Context,
    charge: u64,
) -> bool {
    // SAFETY: forwarded caller contract. The emitted code performs the debit.
    !unsafe { hirsel_core_test_inline_admission(context, charge, 0, true) }
}
