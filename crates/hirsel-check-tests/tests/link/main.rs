hirsel_guard::install!();

mod archive;
mod debug;

fn host_target() -> hirsel_core_layout::Target {
    hirsel_core_layout::Target::from_triple(hirsel_driver_fixtures::host_triple())
        .expect("supported test host")
}

/// A compiler identity for tests that pass one through without checking it.
const TEST_COMPILER: hirsel_core_ids::CompilerIdentity =
    hirsel_core_ids::CompilerIdentity::new(hirsel_core_ids::ContentHash([0xc1; 32]));
