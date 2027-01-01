# Media kernels

Build this package in release mode and compile the peer with Rust 2021, optimization level 3, fat LTO and one codegen unit. Use the same target CPU for both. Run either binary with `list` for names and suggested rounds, then with `ROUNDS KERNEL` for picoseconds per logical iteration and a hexadecimal digest. A packed pixel group or a butterfly counts as one iteration.

Each round swaps two seeded input elements before running the kernel. Setup and the final pass over every output element are outside the clock. Each round also contributes an output sample or the full scalar reduction. The seed and swaps are identical in both programs.

The ledger links independent arithmetic reductions to FFmpeg checkasm registrations. Item numbers locate the registration line in the pinned file. Named operations passed through a common check are separate rows. Alignment, CPU dispatch, data patterns and run-time parameter sweeps are fixture choices. Notes identify the selected inner operation. A row represents that operation, without claiming conformance of the enclosing codec. The corpus also retains companion kernels from the image, signal, inference and byte-processing survey. Only rows with a checkasm source count towards FFmpeg coverage.
