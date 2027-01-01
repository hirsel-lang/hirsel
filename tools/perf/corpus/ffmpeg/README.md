# Media kernels

Build this package in release mode and compile the peer with Rust 2021, optimization level 3, fat LTO and one codegen unit. Use the same target CPU for both. Run either binary with `list` for names and suggested rounds, then with `ROUNDS KERNEL` for picoseconds per logical iteration and a hexadecimal digest. A packed pixel group or a butterfly counts as one iteration.

Each round swaps two seeded input elements before running the kernel. Setup and the final pass over every output element are outside the clock. Each round also contributes an output sample or the full scalar reduction. The seed and swaps are identical in both programs.

The ledger links independent arithmetic reductions to FFmpeg checkasm registrations. Item numbers locate the registration line in the pinned file. Named operations passed through a common check are separate rows. Alignment, CPU dispatch, data patterns and run-time parameter sweeps are fixture choices. Notes identify the selected inner operation. A row represents that operation, without claiming conformance of the enclosing codec. The corpus also retains companion kernels from the image, signal, inference and byte-processing survey. Only rows with a checkasm source count towards FFmpeg coverage.

## Inventory at the pinned revision

The 106 test translation units contain 307 registration sites after comments are removed. These comprise 304 calls to `check_func`, two to `check_key` and one to `checkasm_check_key`. The harness and the bundled checkasm support library supply infrastructure. The ledger expands static function lists and named modes at shared sites into 623 items. Of these, 499 introduce a kernel and 124 reuse one. No sites are unaccounted for. The 55 additional probes bring the executable list to 554.

Coverage is by source registration and arithmetic operation. Dynamic combinations of sizes, bit depths, alignments, angles and filter coefficients do not each have a separate port. For example, an inverse transform can contribute its column pass, and a motion filter can contribute one fractional position. The Hirsel and Rust programs compare those reduced computations on seeded data. They do not execute FFmpeg or its assembly implementations.
