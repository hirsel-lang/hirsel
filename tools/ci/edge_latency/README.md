# Edge latency

The [Linux workflow](../../../.github/workflows/linux-ci.yml) builds the
168-module fixture, the native release Edge server and the loopback prep
entry point. Prep checks all fingerprinted preloads and uses curl with
TLS 1.3 and a pin derived from the generated leaf. It checks decompressed
HTML and JavaScript against the originals in both Alt-Svc modes.

## Timing setup

Use an isolated Linux timing host, a fresh shared work directory for each
protocol, the same CPU allocation for both servers and the same Chrome and
ChromeDriver build. Keep the browser sandbox enabled. Network namespaces
and capture rights are operator grants. Neither entry point invokes sudo.

Prepare two private network namespaces with loopback up. Connect them with
a veth pair named `vs` (server, 10.209.0.1/30) and `vc` (client, 10.209.0.2/30).
In each namespace apply `tc qdisc add dev DEVICE root netem delay 20ms` to its
veth, with zero loss. Both entries check the local qdisc. Remove the two disposable namespaces
after the run. Keep both terminals in the checkout root and use the same
absolute work path in each namespace.

Keep the timed client unprivileged. Linux Exec sets `no_new_privs`, so a
file capability on tcpdump cannot grant capture rights at launch. Use the
`tcpdump` profile for a capture controller that asks an operator process
in the client namespace to run the command below on `vc`. On SIGINT the
controller must stop that capture and wait for tcpdump to finish writing
the phase's pcap before reporting its exit status.

Build the external peer from these source archives, checking SHA-256 first.

- [nginx 1.30.8](https://nginx.org/download/nginx-1.30.8.tar.gz)
  `f867314ada32e717b949930859656c48a72dc6657aec598db58af2f98a40e1c1`
- [OpenSSL 3.5.4](https://github.com/openssl/openssl/releases/download/openssl-3.5.4/openssl-3.5.4.tar.gz)
  `967311f84955316969bdb1d8d4b983718ef42338639c621ec4c34fddef355e99`

Unpack side by side. In the nginx source directory run

```sh
./configure --with-openssl=../openssl-3.5.4 --with-http_ssl_module \
  --with-http_v2_module --with-http_v3_module --with-http_gzip_static_module \
  --without-http_rewrite_module
make -j2
```

Generate `$work/dist` as in the workflow. Build the same release server
with the same 512 MiB root limit and replace the loopback grant with

```sh
--grant 'Net=Listen 10.209.0.1/32 0-65535;UdpBind 10.209.0.1/32 0-65535;UdpSend 10.209.0.2/32 1-65535'
```

`Listen` and `UdpBind` name the server. HTTP/3 replies need `UdpSend` for
the client's destination address and port, even when the server already
received a datagram from that client. See [NET-15](../../../docs/spec/net.md#net-15-udp-rules).

Build the [identity oracle](../../tests/_support/identity.go)
with Go as in the workflow. Set absolute image paths in
`$work/exec.hdata` using the workflow's Exec policy syntax. Make the images
non-writable. Each profile needs a directory named `work` pointing at
`$PWD/$work`, except `edge` which runs from the checkout root so its Dir
grants resolve. Use these profiles and argument lists.

| Profile | Arguments |
| --- | --- |
| edge | `10.209.0.1 h2` or `10.209.0.1 h3` |
| nginx | `-V` and `-p ./ -c nginx.conf` |
| identity | `cert` and `der` with fixture arguments |
| gzip | `-dc --` followed by a sidecar path |
| curl | Same prefix as prep |
| tc | `qdisc show dev vs` and `qdisc show dev vc` |
| chromedriver | `--version` and `--port=0`, with HOME and PATH fixed |
| tcpdump | `--immediate-mode -U -i vc -s 96 -w` followed by the capture name and `host 10.209.0.1` |

## Run

In the server namespace use the following commands. The data limit
applies to both child servers. The peer creates its own certificate,
checks the pinned software versions, checks all 676 representations and
two revalidations, then publishes ports and pins in `ready.json`.

```sh
work=target/edge-latency
profiles="$work/exec.hdata edge,nginx,identity,gzip,curl,tc"
hirsel build tools/ci/edge_latency --frozen --entry local/edge_latency@1/main/peer \
  --dir "$work" --grant "Exec=$profiles" --grant Args --grant Tasks --grant Clock \
  --grant Stdout --grant Stderr --grant Stdin -o "$work/peer"
prlimit --data=2147483648 -- "$work/peer" "--hirsel-exec=$profiles" h2
```

After readiness, in the client namespace run

```sh
work=target/edge-latency
profiles="$work/exec.hdata chromedriver,tcpdump,tc"
hirsel build tools/ci/edge_latency --frozen --entry local/edge_latency@1/main/timed \
  --dir "$work" --grant "Exec=$profiles" --grant Args --grant Tasks --grant Clock \
  --grant Stdout --grant Stderr --grant 'Net=Connect 127.0.0.1/32 1-65535' -o "$work/timed"
"$work/timed" "--hirsel-exec=$profiles" gate "$HOME/.local/share/hirsel-browser/current/chrome" "$PWD/$work" 5
```

Press Enter in the server terminal after the client exits. Repeat with
`h3` in a fresh work directory. The client alternates pair order and
records cold, warm and fresh-browser warm loads with one pcap each.
`report.json` includes the samples and medians in microseconds. A valid
gate requires cold p50 at or below nginx and warm p50 at most 110 ms.
A miss exits 1 in `gate` and 0 in `measure`. Invalid or unsupported runs
exit 2 in either mode.
