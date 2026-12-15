//! Composition root for the native archive. Only a granted Loader entry references
//! the pool resolver. Other executables link just their required runtime members.
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

// Compile the shared PACK join against this archive's kernel, not against
// the launcher Pack crate's recording runtime.
#[path = "../../hirsel-pack/src/pools.rs"]
mod pools;
use pools::pool;
#[path = "../../hirsel-pack/src/runtime.rs"]
mod runtime;
mod slab_host;

enum Row {
    Fixed(Option<*const ()>),
    Decode,
}

macro_rules! address {
    (hirsel_core_data_decode) => {
        Row::Decode
    };
    ($symbol:ident) => {
        Row::Fixed(hirsel_core_rt::pack_rows::$symbol)
    };
}

macro_rules! allowed {
    ($symbol:ident $class:ident) => {
        match hirsel_mod::Class::$class {
            hirsel_mod::Class::Pure | hirsel_mod::Class::Metered | hirsel_mod::Class::Task => {
                address!($symbol)
            }
            _ => Row::Fixed(None),
        }
    };
}
macro_rules! addresses {
    ($($symbol:ident $class:ident $($authority:ident)?,)*) => { &[$(allowed!($symbol $class)),*] };
}

#[cfg(target_vendor = "apple")]
core::arch::global_asm!(
    ".private_extern ___hirsel_pool_address",
    ".private_extern ___hirsel_open_bound"
);
#[cfg(not(target_vendor = "apple"))]
core::arch::global_asm!(
    ".hidden __hirsel_pool_address",
    ".hidden __hirsel_open_bound"
);

#[unsafe(export_name = "__hirsel_pool_address")]
fn address(index: u32, decode: usize) -> Option<usize> {
    const ROWS: &[Row] = hirsel_core_ids::native_imports!(addresses);
    match ROWS.get(index as usize)? {
        Row::Fixed(pointer) => pointer.map(<*const ()>::addr),
        Row::Decode => Some(decode),
    }
}

#[unsafe(export_name = "__hirsel_open_bound")]
unsafe fn open_pool(data: *const u8, len: usize, resolve: fn(u32) -> Option<usize>) -> u64 {
    static POOLS: OnceLock<Mutex<HashMap<Vec<u8>, u64>>> = OnceLock::new();
    // SAFETY: the generated entry pins the name for the call.
    let name = unsafe { std::slice::from_raw_parts(data, len) };
    let mut pools = POOLS.get_or_init(Mutex::default).lock().unwrap();
    if let Some(handle) = pools.get(name) {
        return *handle;
    }
    let installed = hirsel_compiler::Caps::HOST.output_bytes;
    let config = pools::config(
        resolve,
        0,
        hirsel_mod::Mask::PURE,
        installed as usize,
        installed,
        hirsel_compiler::DEFAULT_RETIRED_BYTES,
    );
    let Ok(loader) = pools::start(config) else {
        return 0;
    };
    let handle = pools::loader_handle(loader).expect("registered pool must have a Loader handle");
    pools.insert(name.to_vec(), handle);
    handle
}
