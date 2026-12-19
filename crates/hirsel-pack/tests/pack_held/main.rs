use hirsel_core_ids::ContentHash;
use hirsel_mod::Mask;
use hirsel_rt_kernel::Context;
use hirsel_rt_kernel::run_stop::{Execution, ExecutionScope};
use hirsel_rt_kernel::tasks::layout::ValueLayout;

hirsel_guard::install!();

#[repr(C)]
struct Admission {
    handle: usize,
    available: u64,
}

unsafe extern "C" {
    fn hirsel_core_held_new(
        context: *mut Context,
        value: *const u8,
        witness: *const [u8; 32],
        charge: u64,
        layout: &ValueLayout,
    ) -> Admission;
    fn hirsel_core_held_take(handle: usize, witness: *const [u8; 32], output: *mut u8) -> bool;
}

fn witness() -> [u8; 32] {
    let name = b"u64".as_slice();
    let native = ContentHash::of_parts("hirsel.core-closure.v4", [name]);
    let mut graph = Vec::from(1u32.to_le_bytes());
    graph.extend_from_slice(&3u32.to_le_bytes());
    graph.extend_from_slice(name);
    graph.push(1);
    graph.extend_from_slice(&native.0);
    graph.extend_from_slice(&[0; 16]);
    ContentHash::of_parts("hirsel.held-type.v1", [name, &native.0, &graph]).0
}

#[test]
fn prelinked_pools_keep_distinct_held_domains() {
    let pool = || {
        let loader = hirsel_pack::start(hirsel_pack::config(
            0,
            Mask::PURE,
            0,
            0,
            hirsel_compiler::DEFAULT_RETIRED_BYTES,
        ))
        .unwrap();
        hirsel_pack::loader_handle(loader).unwrap()
    };
    let a = pool();
    let b = pool();
    let producer = Execution::in_pool(a).unwrap();
    let foreign = Execution::in_pool(b).unwrap();
    let consumer = Execution::in_pool(a).unwrap();
    let hash = witness();
    let value = 17u64;
    let layout = ValueLayout {
        bytes: 8,
        align: 8,
        logical: 8,
        clean: None,
    };
    let _producer = unsafe { ExecutionScope::enter(&producer) };
    let mut ctx = hirsel_rt_kernel::context::new(4096);
    let held = unsafe {
        hirsel_core_held_new(&raw mut ctx, (&raw const value).cast(), &hash, 40, &layout).handle
    };
    let mut output = 0;
    let took = {
        let _foreign = unsafe { ExecutionScope::enter(&foreign) };
        unsafe { hirsel_core_held_take(held, &hash, (&raw mut output as *mut u64).cast()) }
    };
    assert!(!took);
    assert_eq!(output, 0);
    let _consumer = unsafe { ExecutionScope::enter(&consumer) };
    assert!(unsafe { hirsel_core_held_take(held, &hash, (&raw mut output as *mut u64).cast()) });
    assert_eq!(output, value);
}
