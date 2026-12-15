//! Native frame storage for lexical step scopes.
//!
//! Every native row that opens a lexical `bound steps` scope (`step_enter_at`,
//! `step_enter_clamped`, and a fused `contain_enter`) passes the address of one
//! slot in its caller's frame. The runtime writes the scope's bound record there
//! and links it on the task context until the matching leave or catch row. The
//! slot belongs to the frame, so opening a scope never allocates; its stack
//! check covers the slot as any other frame storage. It carries no logical
//! charge.

/// Bytes each lexical step scope reserves in its native frame.
pub const BOUND_SLOT_BYTES: u64 = 48;
/// Alignment of that slot in bytes.
pub const BOUND_SLOT_ALIGN: u64 = 8;

const _: () = assert!(BOUND_SLOT_ALIGN.is_power_of_two());
const _: () = assert!(BOUND_SLOT_BYTES.is_multiple_of(BOUND_SLOT_ALIGN));
