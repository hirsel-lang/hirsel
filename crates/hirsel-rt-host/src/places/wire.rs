//! HC-6 same-host Place links (`places.wire`, `places.accept`). The launcher directory
//! has no link carrier yet, so every open and accept answers `Unavailable` and no link
//! exists to send or receive on. Nothing here resolves, dials or wakes.
use hirsel_rt_kernel::{
    Context,
    process::View,
    provider::{Buffer, Outcome},
};

fn unavailable() -> Outcome {
    Outcome {
        value: u64::from(super::UNAVAILABLE),
        ..Outcome::default()
    }
}

/// # Safety
/// The execution owns both grants, borrows the two views and lends an empty reply carrier.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_place_link_open(
    _context: *mut Context,
    _places: u64,
    _net: u64,
    _place: *const View,
    _base: *const View,
    _output: *mut Buffer,
    _site: u64,
) -> Outcome {
    unavailable()
}

/// # Safety
/// The execution owns the link and borrows the frame.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_place_link_send(
    _context: *mut Context,
    _link: u64,
    _frame: *const View,
    _site: u64,
) -> Outcome {
    unavailable()
}

/// # Safety
/// The execution owns the link and lends an empty frame carrier.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_place_link_recv(
    _context: *mut Context,
    _link: u64,
    _output: *mut Buffer,
    _site: u64,
) -> Outcome {
    unavailable()
}

/// # Safety
/// The execution lends an empty accept carrier.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_place_link_accept(
    _context: *mut Context,
    _output: *mut Buffer,
    _site: u64,
) -> Outcome {
    unavailable()
}
