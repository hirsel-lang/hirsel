# Front reverse-proxy peer benchmark

Compares `hirsel.ai/front` (adapted from public `hirsel-lang/front` commit `402fa1f72d6a762ee8f40eded8039440a964e4a6`) against three production reverse proxies on the same Linux loopback fixture:

- **nginx** `1.28.3` (`nginx.conf`, 1 worker, `sendfile on`, `gzip_static on`, 32 keepalive upstream connections, `limit_req_zone` rate limiting, TLS 1.3 `TLS_AES_128_GCM_SHA256`)
- **Caddy** `2.10.2` (`Caddyfile`, `GOMAXPROCS=1`, HTTP/1.1, 32 idle upstream connections, gzip sidecar rewrite, TLS 1.3; excluded from `rate` because stock Caddy ships no rate limiter)
- **Pingora** `0.9.1` (`peer/`, `pingora-core` + `pingora-proxy` `0.9.1`, 1 thread, 32-entry upstream keepalive pool, atomic `ArcSwap` policy reload over Unix socket, TLS 1.3 `TLS_AES_128_GCM_SHA256`)

## Source adaptations

The fixture uses the local SDK’s manifests, grants and inferred suspension effects. It borrows response headers and reuses the per-connection reply channel to hold an active lease until completion. The ledger reserves one return slot per live lease so a dropped reply or a disconnected client can release its claim even with a full request queue. Rate and reload still require zero dropped requests.

## Rows

All 13 rows verify HTTP status, media type, encoding, `Content-Range` / `ETag` / `X-Origin` headers, and exact SHA-256 response digests before and after the timed closed-loop run:

| Row | Workload | Peers |
|---|---|---|
| `4k` | 4 KiB static asset over HTTP/1.1 Unix intake | nginx, Caddy, Pingora |
| `64k` | 64 KiB static asset | nginx, Caddy, Pingora |
| `1m` | 1 MiB static asset | nginx, Caddy, Pingora |
| `range` | `Range: bytes=113-4208` partial 206 response | nginx, Caddy, Pingora |
| `304` | Conditional `If-None-Match` 304 validation | nginx, Caddy, Pingora |
| `gzip` | Precompressed level-6 `.gz` sidecar | nginx, Caddy, Pingora |
| `zstd-identity` | `Accept-Encoding: zstd` identity fallback | nginx, Caddy, Pingora |
| `proxy` | 4 KiB reverse-proxied `/relay` with `Host` rewrite and `X-Discard` strip | nginx, Caddy, Pingora |
| `stream` | 256 KiB streamed `/stream` reverse proxy | nginx, Caddy, Pingora |
| `tls-proxy` | 4 KiB reverse proxy over TLS 1.3 | nginx, Caddy, Pingora |
| `tls-stream` | 256 KiB streamed reverse proxy over TLS 1.3 | nginx, Caddy, Pingora |
| `rate` | Rate-limited `/rate` after verifying `/limit` returns `429` | nginx, Pingora |
| `reload` | 3 live alternating config reloads under continuous traffic (0 drops required) | nginx, Caddy, Pingora |

## Peer cache

`setup` builds `front-bench`, `front`, and `pingora-front` (`RUSTFLAGS='-C target-cpu=x86-64-v3' cargo build --release --locked`) and locates `nginx` and `caddy` from `$HOME/.cache/hirsel-bench-peers/front-proxy` (or `PATH`). Ports `19441`–`19444` must be free on the measurement host.
