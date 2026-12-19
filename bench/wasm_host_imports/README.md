# Contained calls

The import-floor summary reads the original scalar and allocation logs.
For a Task instance lifecycle comparison, use the existing contained law
package and its pinned guest and host callbacks.

```sh
hirsel build core/programs/wasm_laws --release --backend llvm \
  --entry hirsel.ai/wasm_laws@1/bench/main --grant Foreign=hirsel.ai/wasm_laws@1/laws/Box \
  --grant Clock --grant Stdout --grant Tasks --set build.workers=4 --set build.root_limit=67108864 -o wasm
./wasm memory
./wasm callback
```

Each of 256 fresh tasks times three batches of 64 calls. Cold includes
initial instantiation. Reuse keeps that task's instance. Reset includes
re-instantiation after an out-of-bounds trap outside the timer. The entry
counter must prove all three lifetimes. Memory copies and sums a 4096-byte
ramp on each call. Callback invokes the guest's clock import once per call
and checks its fixed status. Neither case times compilation or process startup.

Each line gives `RESULT phase samples calls_per_sample total_ns p99_batch_ns`.
Throughput is total calls divided by total sampled time. Peak process memory
covers all three phases together.
