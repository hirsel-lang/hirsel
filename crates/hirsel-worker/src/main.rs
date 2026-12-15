//! The Compiler capability workers that link no code-generation engine.
use hirsel_compiler_worker::{Registry, module::Program};

#[cfg(feature = "mimalloc")]
hirsel_guard::install!(mimalloc::MiMalloc: mimalloc::MiMalloc);
#[cfg(not(feature = "mimalloc"))]
hirsel_guard::install!();

fn main() {
    hirsel_core_ids::ice::install();
    hirsel_core_check::working_sets::configure_allocator();
    hirsel_host_tools::close_inherited_descriptors();
    std::process::exit(hirsel_compiler_worker::serve(
        hirsel_compiler_id::IDENTITY,
        Program {
            code: include_bytes!(concat!("../submission.", "ir")),
            digest: include_bytes!(concat!("../submission.", "digest")),
        },
        Registry {
            program: include_bytes!(concat!("../registry.", "ir")),
            digest: include_bytes!(concat!("../registry.", "digest")),
        },
    ));
}
