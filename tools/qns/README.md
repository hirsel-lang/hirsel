# QNS gate

`tools/qns/gate` is a native Hirsel program that qualifies two QUIC Interop Runner (qns) servers:

- the HQ endpoint, `tools/qns/endpoint.hirsel` on pinned `h3`, `quic` and `bitpack` sources;
- the live Edge Front HTTP/3 endpoint, `core/programs/wire/qns_h3.hirsel`.

The gate has five modes.

- `loopback` builds both endpoints and runs the seven cases over loopback UDP: handshake,
  transfer, multiplexing, retry, resumption, zerortt and http3.
- `image` runs loopback, then builds the full server image from `Dockerfile`.
- `h3-image` builds only the HTTP/3 image. `tools/tests/qns_external.py` runs that image against
  the pinned quinn and quiche clients.
- `h3spec` builds the HTTP/3 endpoint and runs h3spec 0.1.15 against it.
- `h2spec` runs h2spec 2.6.0 in strict mode against the HTTP/2 endpoint built
  and pinned by Linux CI. Its two Exec profiles bind the server and client
  binaries. All 147 cases must run. Only `generic/5/15` and `http2/6.10/1`
  must fail because the client assumes a 4096-byte dynamic table after
  negotiating a 128-byte limit.

## How h3spec passes

h3spec's own summary line is the oracle for its case lines: the gate refuses output whose counts
disagree with it. A run passes only when all of these hold:

- an unknown-CA control run fails with `TLSUnknownCa` before ALPN, so h3spec checks the chain;
- all 86 cases execute and none is pending;
- the only failure is the over-long-frame case, which upstream h3spec gets wrong, and it must
  show the close the endpoint actually sends;
- every case negotiates `h3` against the endpoint's own port;
- a case with no logged connection evidence runs again alone, up to five times, until a run
  shows it with the same result.

## How a case passes

Each case depends only on the endpoints it runs: its own server, plus the HQ client. A failed
build fails only the cases that use that endpoint; every other case still runs.

The served files are SHA-256 counter-mode payloads, so the gate knows each file's bytes
independently of either endpoint. A case passes only when all of these hold:

- every download equals its fixture byte for byte;
- each 404 leaves no file behind;
- resumption reports `resumed=true`;
- zerortt reports `early_data_accepted=true`, with the exact early byte count and the same set
  of early GETs on the server.

## Build and run

The gate spawns these external programs through an Exec policy, one profile each:

| Profile | Program | Restriction |
| --- | --- | --- |
| `hirsel` | the CLI | none |
| `endpoint` | `/usr/bin/env` | runs only the two endpoint paths the gate builds |
| `identity` | the Go oracle `tools/tests/_support/identity.go` | `cert-ed25519` only |
| `docker` | docker | `build` only |
| `h3spec` | h3spec 0.1.15 | `--debug` first; CA paths come from the gate |

The CLI writes build outputs only beneath its working directory, so the work directory must lie
inside the checkout. Use `target/qns/work`, which is ignored by git.
`.github/workflows/linux-ci.yml` writes the policy inline and is the reference.

```bash
work=$PWD/target/qns/work
hirsel build tools/qns/gate --offline --grant Stdout --grant Clock --grant Random \
  --grant ReadOnlyDir=/ --dir "$work" --grant "Exec=target/qns/exec.hcfg hirsel,endpoint,identity" \
  -o target/qns/qns-gate
target/qns/qns-gate "--hirsel-exec=target/qns/exec.hcfg hirsel,endpoint,identity" loopback \
  --repo "$PWD" --work "$work" --h3-src H3 --quic-src QUIC --bitpack-src BITPACK
```

Approve every profile the gate was built with in `--hirsel-exec`, and keep each profile's
`sha256` current. A missing approval or a stale hash stops the gate at startup with exit 103.
If an executable changed, stderr names the profile whose SHA-256 pin no longer matches.

The gate runs on one thread and polls every live child pipe in 20 ms slices. A child that
fills one pipe never stalls while the gate reads another.

## Container entrypoint

`Dockerfile` carries the qns entrypoint inline. An unsupported role or case exits 127. The
entrypoint also:

- converts the runner's PEM chain and key to DER;
- mints the fleet KEK;
- starts the GOAWAY drain when `SERVER_PARAMS=goaway`.
