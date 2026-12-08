//! An execution-bound outgoing call to a birth of the Hub's class.
use std::time::{Duration, Instant};

/// One execution-bound outgoing call. The source cannot supply its own slot or class.
///
/// # Safety
/// The execution owns `grant`, borrows the two input views and lends an empty reply carrier.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_child_call(
    context: *mut hirsel_rt_kernel::Context,
    grant: u64,
    birth: *const hirsel_rt_kernel::process::View,
    start: u32,
    input: *const hirsel_rt_kernel::process::View,
    timeout_ms: u32,
    output: *mut hirsel_rt_kernel::provider::Buffer,
    site: u64,
) -> hirsel_rt_kernel::provider::Outcome {
    use hirsel_rt_kernel::provider::Outcome;
    let issued = Instant::now();
    let refuse = |value| Outcome {
        value,
        ..Outcome::default()
    };
    // SAFETY: the caller lends live carriers for the duration of the operation.
    unsafe {
        let d = super::designation(context, grant);
        if !matches!(d.slot, super::Slot::ChildCall) {
            return refuse(super::DENIED);
        }
        if timeout_ms == 0 {
            return refuse(20);
        }
        if (*input).len > 65_536 {
            return refuse(21);
        }
        if (*birth).len != 41 || start > 1 {
            return refuse(22);
        }
        let mut place = [0; 41];
        place.copy_from_slice(std::slice::from_raw_parts((*birth).data, 41));
        if !hirsel_core_ids::launch::exchange::valid_birth(&place) {
            return refuse(22);
        }
        let timeout = timeout_ms.min(10_000);
        let argument = if (*input).len == 0 {
            Vec::new()
        } else {
            std::slice::from_raw_parts((*input).data, (*input).len).to_vec()
        };
        let outgoing = super::Outgoing::Numbered {
            slot: d.param,
            timeout_ms: timeout,
            child: Some((start == 1, place)),
            argument,
            end: issued + Duration::from_millis(u64::from(timeout)),
        };
        super::send_frame(context, d, grant, outgoing, None, output, site)
    }
}
