# Async I/O benchmark corpus

Matched loopback socket, stream, file, HTTP/1.1 and service-pattern benchmarks across Hirsel, Rust on Tokio, and Go. Every kernel does equal deterministic work and prints an identical digest. All network traffic stays on loopback (`127.0.0.1` or a temporary Unix domain socket in the working directory).

## Layout

- `hirsel.hdata`, `main.hirsel`, `sockets.hirsel`, `sockets_ext.hirsel`, `streams.hirsel`, `streams_ext.hirsel`, `http.hirsel`, `http_ext.hirsel`, `services.hirsel`: Hirsel package (`local/corpus_async_io`).
- `tokio/`: Rust peer pinned to `tokio = "=1.55.1"`, `hyper = "=1.13.1"`, `hyper-util = "=0.1.22"`, `http = "=1.6.0"`, `http-body-util = "=0.1.5"`, `bytes = "=1.12.2"`.
- `go/`: Go peer (`net`, `net/http`, `bufio`, `os`).
- `run/`: Hirsel runner that builds all three binaries, runs interleaved pinned samples with `perf stat`, `/usr/bin/time`, and `strace -c -e futex`, checks digests, and writes `raw.tsv`, `metrics.tsv`, and `gaps.tsv`.
- `ledger.tsv`: provenance of every ported cell.

## Running

```sh
export HIRSEL_CACHE_DIR="$HOME/.cache/hirsel"
h="$HIRSEL_CACHE_DIR/live/hirsel"
"$h" build tools/perf/corpus/async-io/run -o /tmp/async-io-run
/tmp/async-io-run "$h" "$(command -v cargo)" "$(command -v go)" 2 2,3,4,5 "$PWD/results/async-io" "$PWD/tools/perf/corpus/async-io"
```

Pass `--long` at the end for 5x rounds.
