# QNS gate

`tools/qns/gate` is a native Hirsel program that exercises two QUIC Interop Runner (QNS) endpoints.

- `tools/qns/endpoint.hirsel` provides HQ and the HTTP/3 client on the `h3@6`, `quic@3` and `bitpack@1` roots in `core/vendor`.
- `core/programs/wire/qns_h3.hirsel` serves HTTP/3 through the live Edge Front.

The gate has six modes.

- `loopback` builds both endpoints and runs seven cases over loopback UDP covering handshake,
  transfer, multiplexing, retry, resumption, zerortt and http3. With `--case http3-loss`, it
  runs just the QNS client against the standalone HTTP/3 fixture in `endpoint.hirsel`.
  This uses the same three files and 404 check as the Edge Front case.
- `image` runs loopback, then builds the full server image from `Dockerfile`.
- `h3-image` builds the HTTP/3 server image. Pass the same three source flags as `loopback`
  to include the HTTP/3 client.
- `interop` runs that image against pinned quinn and quiche peers in the QUIC Interop
  Runner (`--qns-runner`, a checkout at the pinned revision). `--roles server` is the default.
  `--roles client` runs normal and controlled-loss downloads. The scheduled HTTP/3 workflow
  uses `--roles both` for all three transfers per peer. The server-only `--case goaway` serves
  one 1 MiB file and starts its GOAWAY drain when it accepts the request.
- `h3spec` builds the HTTP/3 endpoint and runs h3spec 0.1.15 against it.
- `h2spec` runs h2spec 2.6.0 in strict mode against the HTTP/2 endpoint built
  and pinned by Linux CI. Its two Exec profiles bind the server and client
  binaries. All 147 cases must pass without skips. The stream concurrency
  case runs on a fresh endpoint so other connections cannot consume its
  advertised capacity.

## How an interop cell passes

The upstream runner is the oracle for the transfer. It counts handshakes, checks the QUIC version
and compares every download with its fixture byte for byte. The gate stages the pinned runner
tree beneath the work directory, pins the simulator and implementations, and sets
`CLIENT_PARAMS` for each Hirsel client run. For `goaway`, it replaces the http3 case's
files and server environment. Each edit to a runner source passage requires one exact match.
Each cell has separate logs and runner results. A passing cell requires the following evidence.

- the runner reports `succeeded` for exactly one `http3` cell with the expected server and client
- the client-side trace shows the server's EncryptedExtensions ALPN is exactly `h3`
- the Hirsel client, when used, reports negotiated `h3` and the requested number of drops
- for `goaway`, the client sent one request stream, the server's GOAWAY IDs never increase, and
  the last one is the stream after that request (RFC 9114 §5.2).

The `drop-8` client discards the eighth short-header UDP datagram of at least 1,024 bytes from
the server after issuing the requests. Only that client's receive path drops a packet, before
QUIC can acknowledge it. The transfer must still finish with all bytes intact. The normal
client must record zero drops. Each cell's direction, profile, drop count, verdict and evidence
go to `interop/matrix.json` in the work directory.

The runner's container names and subnets are fixed, so one host runs one cell at a time. Each cell
ends with `docker compose down`, and starts by removing what a killed run left: exited `sim`,
`server` and `client` containers and unused `leftnet` and `rightnet` networks, from any checkout's
runner. It stops running containers only when they came from its own work directory. A cell fails
when it finds another run's containers running.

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
| `endpoint` | GNU `env` | runs only the two endpoint paths the gate builds |
| `identity` | the Go oracle `tools/tests/_support/identity.go` | `cert-ed25519` only |
| `docker` | docker | `build`; `interop` adds `version`, `pull`, `image inspect`, `ps`, `rm`, `network ls`, `network rm`, `compose` |
| `git` | git | `rev-parse HEAD` and `archive -o` of the runner checkout |
| `tar` | tar | `-xf` of that archive |
| `tshark` | tshark >= 4.5 | `--version` and `-n -r` trace reads |
| `editcap` | editcap | `--version`; the runner injects trace secrets with it |
| `runner` | the runner venv's Python, by real path, argv0 `python` with the venv first on `PATH` | `run.py` only |
| `h3spec` | h3spec 0.1.15 | `--debug` first; CA paths come from the gate; `LANG=C.UTF-8` so results carry the `✔`/`✘` marks the gate reads |

The CLI writes build outputs only beneath its working directory, so the work directory must lie
inside the checkout. Use `target/qns/work`, which is ignored by git.
The trusted Exec loader refuses an image with any write bit, so `chmod a-w` each binary you build or
download for a profile. `tools/ci/check/workflows/linux-ci.hdata` writes the policy inline and is the
reference; it also pins the `h3`, `quic` and `bitpack` sources to fixed commits.

```bash
work=$PWD/target/qns/work
hirsel build tools/qns/gate --offline --grant Stdout --grant Clock --grant Random \
  --grant ReadOnlyDir=/ --dir "$work" --grant "Exec=target/qns/exec.hdata hirsel,endpoint,identity" \
  -o target/qns/qns-gate
target/qns/qns-gate "--hirsel-exec=target/qns/exec.hdata hirsel,endpoint,identity" loopback \
  --repo "$PWD" --work "$work"
```

Approve every profile the gate was built with in `--hirsel-exec`. A missing approval stops the
gate at startup with exit 103.

The gate runs on one thread and polls every live child pipe in 20 ms slices. A child that
fills one pipe never stalls while the gate reads another.

## Container entrypoint

`Dockerfile` carries the QNS entrypoint inline. An unsupported role or case exits 127.
The entrypoint handles the following steps for supported roles.

- pins the runner's leaf certificate and passes the requested URLs to the client, which
  downloads each file over one connection into `/downloads`
- converts the runner's PEM chain and key to DER for the server
- mints the fleet KEK for the server
- starts the GOAWAY drain when `SERVER_PARAMS=goaway`.
