# Single-core object transfer benchmark

The client reuses one HTTP/1.1 connection for 8 MiB PUTs or GETs.
The loopback server drains PUTs before replying and sends a prefilled
object for GETs. There is no disk I/O. The client and server run on
separate physical cores. All TLS clients use the same TLS 1.3
AES-128-GCM server.

The Rust peer is the original crate at
1163d25ed7fd1151459fc48aa21dac0392a6eb7f, kept outside the tree as a frozen
offline control. `bench/http/controls.py` pins each of its files by SHA-256,
refuses a missing or altered file, and stages only the checked bytes. The
staged crate still uses this checkout's `crates/hirsel-test-platform`.

On x86-64 Linux, prepare Buck2 as usual, then build the standalone
Rust binary and the Hirsel client. Use a new output directory for each run.

```sh
out=$(mktemp -d)
control=$(mktemp -d)
git archive 1163d25ed7fd1151459fc48aa21dac0392a6eb7f bench/objstore | tar -x -C "$control"
crate=$(python3 bench/http/controls.py objstore "$control" "$out/rust")
bin=$(taskset -c 8-11 cargo build --manifest-path "$crate/Cargo.toml" \
    --locked --release --message-format=json |
    jq -r 'select(.reason == "compiler-artifact" and .executable != null) | .executable')
"$bin" cert "$out/cert"
taskset -c 8-11 python3 bench/objstore/build_client.py "$out/cert" "$out/client"

systemd-run --user --scope --quiet -p MemoryMax=2G -p MemorySwapMax=0 \
    taskset -c 8-11 python3 bench/objstore/run.py smoke \
    --rust "$bin" --cert "$out/cert" --hirsel "$out/client/hirsel" --output "$out/smoke.jsonl"
systemd-run --user --scope --quiet -p MemoryMax=2G -p MemorySwapMax=0 \
    taskset -c 8-11 python3 bench/objstore/run.py time \
    --rust "$bin" --cert "$out/cert" --hirsel "$out/client/hirsel" --output "$out/time.jsonl"
```

The smoke run checks every byte in both directions. The timing run reports 60
interleaved samples of eight requests per cell after one warmup request per
connection. It gates client cycles with perf and locks the local timing cores.
Divide bytes by nanoseconds for GB/s and cycles by bytes for cycles/byte.

Use `instructions` with the shipping client for user instructions. For
allocation counts, build the linked Rust measurement executable and select
the instrumented Hirsel client.

```sh
counted=$(taskset -c 8-11 python3 bench/http/allocations.py "$out/counted" \
    --rust-control "$control")
systemd-run --user --scope --quiet -p MemoryMax=2G -p MemorySwapMax=0 \
    taskset -c 8-11 python3 bench/objstore/run.py allocations \
    --rust "$counted" --cert "$out/cert" --hirsel "$out/client/hirsel-allocations" \
    --output "$out/allocations.jsonl"
```

The Rust executable counts successful calls to five libc allocation APIs
from Rust and the native libraries linked into the executable. Hirsel counts
allocations through its instrumented runtime. The Hirsel DONE marker adds
a small fixed cost per batch.

The default matrix includes `ktls-send` (kernel TLS using ordinary
`IORING_OP_SEND` and fixed-buffer receives). Select `--mode ktls` to
use `IORING_OP_SEND_ZC` for sends of at least 4 KiB on the kTLS socket.
Linux software kTLS may refuse PUT data with `EOPNOTSUPP`. GET has only
a small outbound HTTP head. The ring uses ordinary sends below 4 KiB in
every mode. SEND_ZC usage counts include the warmup
and exclude the TLS handshake. The io_uring client waits for each send's
notification before reusing transmit storage. Buffered rustls uses
registered staging buffers for its ciphertext.
