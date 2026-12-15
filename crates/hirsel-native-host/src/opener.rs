#![no_std]

#[repr(C)]
pub struct View {
    data: *const u8,
    len: usize,
}

unsafe extern "Rust" {
    fn __hirsel_pool_address(index: u32, decode: usize) -> Option<usize>;
    fn __hirsel_open_bound(data: *const u8, len: usize, resolve: fn(u32) -> Option<usize>) -> u64;
}

unsafe extern "C" {
    fn hirsel_core_data_decode(
        cx: *mut (),
        witness: *const (),
        bytes: *const (),
        input: u64,
        depth: u64,
        nodes: u64,
        collection: u64,
        decoded: u64,
        comparison: u64,
        diagnostics: u64,
        validation_steps: u64,
        validation_bytes: u64,
        output: *mut u8,
        site: u64,
    ) -> u8;
}

fn resolve(index: u32) -> Option<usize> {
    // SAFETY: the FORM entry and this resolver live for the whole image.
    unsafe { __hirsel_pool_address(index, hirsel_core_data_decode as *const () as usize) }
}

/// # Safety
/// The linker supplies a view into the executable's immutable pool name table.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_pack_open_pool(name: View) -> u64 {
    // SAFETY: the call borrows the name and retains only a static resolver.
    unsafe { __hirsel_open_bound(name.data, name.len, resolve) }
}
