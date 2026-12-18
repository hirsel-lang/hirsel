hirsel_guard::install!();

mod diagnostics;
mod poison;
mod reachability;

mod reuse;

use hirsel_core_driver::{CheckRequest, LibraryInput};
use hirsel_driver_fixtures::request_inputs;
use std::path::Path;

fn request(source: &str, dir: &Path) -> CheckRequest {
    CheckRequest {
        manifest: None,
        inputs: request_inputs(source, dir),
        store: dir.join("store"),
        library: LibraryInput::Sources,
        entry: None,
    }
}

/// A compiler identity for tests that pass one through without checking it.
const TEST_COMPILER: hirsel_core_ids::CompilerIdentity =
    hirsel_core_ids::CompilerIdentity::new(hirsel_core_ids::ContentHash([0xc1; 32]));
