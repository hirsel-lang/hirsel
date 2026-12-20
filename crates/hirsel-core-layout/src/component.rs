/// The checked limit sits this far below the entry's stack pointer.
const STACK_BUDGET: u64 = 512 << 10;
/// No native frame of the component may exceed this; the stack check runs
/// once its frame is made, so two frames can pass the limit.
const FRAME_CEILING: u64 = 64 << 10;
/// The providers' and the C intrinsics' stack below the deepest frame.
const HOST_CALLS: u64 = 64 << 10;
/// The stack the host must have below its call into the entry.
pub const STACK_ROOM: u64 = STACK_BUDGET + 2 * FRAME_CEILING + HOST_CALLS;
