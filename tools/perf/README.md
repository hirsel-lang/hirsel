# Fleet transport on Boat

Run the private transport check before starting Fleet services. Use a clean
development checkout and a native `hirsel-perf` built from that checkout. Its
`boat` Exec profile must pin a read-only Boat CLI image and use the shared
ledger's data directory. Pass only that profile. Set `data` to that directory
and `perf` to the absolute path of the operator binary.

```sh
export HIRSEL_MAX_JOBS=2
revision=$(git rev-parse HEAD)
hirsel build tools/perf/clients --release --frozen \
  --entry local/perf_clients@1/probe/main \
  --grant Args --grant Stdout --grant Clock --grant Random --grant Tasks \
  --grant 'Net=UdpBind 10.0.0.0/8 38221-38222;UdpSend 10.0.0.0/8 38221-38222;UdpBind 172.16.0.0/12 38221-38222;UdpSend 172.16.0.0/12 38221-38222;UdpBind 192.168.0.0/16 38221-38222;UdpSend 192.168.0.0/16 38221-38222' \
  -o target/fleet-probe
digest=$(sha256sum target/fleet-probe | cut -d' ' -f1)
install -m 500 target/fleet-probe "$data/fleet-probe-$digest"
(cd "$data" && "$perf" "--hirsel-exec=exec.policy boat" \
  --executor boat fleet-transport "$revision" "$digest")
```

The operator reserves two included default machines through the live ledger.
Each has a 300-second TTL, no injected environment, no snapshots, monitoring
disabled and Boat-only ingress. It checks the probe digest locally and on
both guests, then records distinct boot IDs, the sender route and endpoint
observations. The probe sends a random 32-byte challenge directly between
private IPv4 addresses. Only supervision and evidence use the Boat API.
The receiver waits up to 16 seconds and each sender waits up to 3 seconds.
If the default private route delivers no packets, the gate also tries the
provider's private WireGuard interface when present on both guests.

Success requires matching challenge digests at both endpoints and a failed
second exchange after the only listener exits. Exit 75 indicates unavailable
capacity or transport. A failed launch, incomplete observation or unconfirmed
deletion cannot pass. For a pending erasure, check the operation with
`boat --no-update --json deletion status OPERATION_ID`. A completed operation
must match the guest ID. Reservations without confirmed cleanup remain
charged until expiry.

This check qualifies only the observed private UDP path. A blocked result
stops the multi-host run before enrollment. It gives no verdict on Fleet
recovery, co-located placement or installer qualification.
