@private_kernel
fn code_operation(ctx: u64, handle: u64, operand: u64, mode: u8) -> Outcome noalloc {
    result(if mode == 91u8 { 10 } else if mode == 88u8 { 0 - 22 } else { 0 }, 0, 0)
}
