# Private Direct fault shells

Use a native `hirsel-runtime-build` executable. Linux targets also need the
Direct shell's linker prerequisites. Darwin instead needs a native
`hirsel-compiler` executable for its branch veneer. The builds print the
paths to pass to the fixture drivers. Build the [native test driver](../hirsel-native-tests/README.md)
in the same relative output directory for the Linux x86-64 checks.

```sh
make -sf runtime/tests/Makefile HIRSEL="$H" RT_BUILD="$rt_build"
target/runtime-tools/host target/runtime-tools/driver build runtime --private-faults "$rt_build" "$out" linux-x86_64
"$out/launch" "$out/driver" "$out" faults "$H"
target/runtime-tools/host target/runtime-tools/driver build runtime --private-faults "$rt_build" "$out" linux-arm64
target/runtime-tools/host target/runtime-tools/driver build runtime --private-faults "$rt_build" "$out" darwin-arm64 "$compiler"

# Run on Linux x86-64 with a kit containing the Exec helper. The second
# invocation runs the ARM64 disk fixture using the cross GCC sysroot.
store=$HOME/.cache/hirsel/native-build-cache
"$out/launch" "$out/driver" "$out" fault-pipes "$H" "$store"
"$out/launch" "$out/driver" "$out" fault-pipes "$H" "$store" "$qemu_aarch64"
```

All paths below are relative to `$out/private-faults`.

| Fixture input | Linux x86-64 | Linux ARM64 | Darwin ARM64 |
|---|---|---|---|
| `HIRSEL_STORE_CRASH_RUNTIME` | `linux-x86_64/w2.shell` | — | — |
| `HIRSEL_DISK_FAULT_RUNTIME` | `linux-x86_64/disk.shell` | `linux-arm64/disk.shell` | `darwin-arm64/sim.shell` |
| `HIRSEL_DISK_FAULT_ARCHIVE` | `linux-x86_64/disk.a` | `linux-arm64/disk.a` | `darwin-arm64/libhirsel_direct_sim_v1.a` |

Use the W2 shell with `tools/nightly-vopr.sh build` and the disk shell
with the [Store fixture builder](../../tools/store-chaos/README.md#disk-fixtures).
On Darwin, stage the matching archive with the shell in a **private** kit
using `stage-darwin runtime "$rt_build" "$kit" SIM_DIR "$zig_tbd"` with
`$out/private-faults/darwin-arm64` as SIM_DIR. The Sim veneer
has the standard import table. The archive supplies the fault implementation.
Keep these artifacts out of release kits.

Both profiles use the Sim ABI. The compiler must enter via `os_run` with
the argument views, single directory grant and parameter list in OsConfig.
Use `entry_grant`, `args_get`, `args_len`, `host_op`, `host_dir_entry`,
`host_at`, `host_stat`, `hostfile_drop`, `host_io` and `host_clock` for fixture
effects. Inline file and stream syscalls bypass the provider. The Linux
shell and Darwin archive expose `hirsel_core_fault_disk` or
`hirsel_core_fault_w2` for detection.

The W2 profile accepts a single HFL1 plan. It runs the
Store crash model across init, write and recovery, or only recovery for
`HIRSEL_W2_LOAD_DIR`. All tasks share one worker, whatever width the
fixture was built with, so the same plan always takes the same steps. A
numbered cut past the last step exits 120 and names the cut and the steps
taken. The disk profile supports ordinary setup and dump
runs and HFD1 runs against the granted root. It binds the plan to the
executable digest and directory identity before entry. Receipts cover
synchronous writes, manifest publication and durability barriers. Direct
uses synchronous I/O here and refuses ring-only plans. The Linux smoke
drives both controllers through the linked runtime entry points with a
small native fixture. Running the Store workloads also requires compiler
lowering that routes the fixture effects through those entry points.

## Launching from Hirsel

Pin the private fixture and its arguments in the Exec policy. Use the
store as the working directory and call `exec.spawn` with `Piped` for all
three streams. The private shell checks for distinct anonymous pipes in
the expected directions. It duplicates the control endpoints above fd 31
with close-on-exec and hides the raw input from the fixture. The original
numeric options still require an anonymous connected Unix stream at fd
32 or higher for disk, or 3 or higher for W2.

### Disk on Linux and Darwin

1. Pass `--hirsel-fault-disk=stdio` first, followed by the normal fixture
   arguments. The shell consumes this option. Plain setup and dump runs
   without the option keep ordinary stdio.
2. Send the unchanged 64-byte HFD1 plan on stdin. Read the eight-byte
   invocation echo on stderr, followed by HFD1 events (74 bytes and then
   the name length at byte 5). This stream is exclusively binary. Drain
   it concurrently with stdout, which carries the original fixture output
   including recovery rows, `READY`, `ACK` and `CUT`.
3. After `READY`, send one operation as bytes `[0, op]`. To arm a deferred
   fault for that operation, send `[1, 0, op]` instead. Only the single
   payload byte reaches the fixture. Wait for its reply before sending
   the next operation.
4. On a hold (action 1), verify the inode, complete the fill and send
   `[2]` on stdin to resume. Service holds even during startup. Close stdin
   after the last reply and drain both outputs to EOF. A cut (action 2)
   still exits 86. Invalid plans, malformed control and incomplete commands
   exit 120. EOF between operations is ordinary fixture EOF.

### W2 on Linux x86-64

Pass only `--hirsel-fault-fixture=stdio`. Write the HFL1 plan to stdin
and close it. The first 19 stderr bytes are the existing acknowledgement
(`00 01 07` followed by the first 16 plan bytes). Later stderr bytes are
diagnostics. Stdout carries fixture output. The [test controller](tests/stdio.hirsel)
exercises both protocols with bounded fixture output.

## Loopback reset proxy

Launch `rst-proxy <origin-port> manual|once|always` with all three streams
`Piped`. The proxy prints `READY <port>\n` on stdout and handles one TCP
connection at a time. Both the ephemeral listener and the upstream destination
use IPv4 loopback. Point the client at the printed port and run the test
relay on the origin port. The relay owns record parsing and truncation.

* `manual` starts each connection unarmed. After accepting the upstream
  connection, send one ASCII `R` on stdin and wait for `ARMED\n` on stdout
  **before** ending the upstream write half. Omit the command for clean retries.
* `once` arms the first connection only. `always` arms every connection.
  Neither mode needs a command.

On upstream EOF, the proxy forwards the entire prefix. Armed connections
wait for the TCP send queue to empty before `SO_LINGER {1, 0}` and close.
Unarmed connections close normally. Keep stdin open until the client sees
the result. Closing stdin stops even an active proxy (exit 0). Invalid
arguments exit 64. Invalid commands and transport failures exit 120.

Build this private executable separately from the Sim archives. From the
checkout root on Linux x86-64, use a relative output directory.

```sh
f=runtime/private-faults
"$rt_build" --runtime-build --emit=obj "$f/rst" "$f/rst/linux.hirsel" > "$out/rst.o"
cc -Wl,-z,noexecstack,--defsym,main=hirsel_core_fault_rst "$out/rst.o" -o "$out/rst-proxy"
chmod 500 "$out/rst-proxy"
```

For Linux ARM64 add `--target=linux-arm64` and link with `aarch64-linux-gnu-gcc`.
For Darwin ARM64 use `--target=darwin-arm64` and `rst/darwin.hirsel`, then
link with `-e _hirsel_core_fault_rst` and libSystem.

The [Exec tests](tests/rst/laws.hirsel) distinguish a reset after the exact
prefix from clean EOF and check shutdown with and without a live client.

```sh
mkdir -p "$out/laws"
cp "$f"/tests/rst/*.hirsel "$out/laws/"
cp "$f/tests/rst/hirsel.hdata.in" "$out/laws/hirsel.hdata"
(
    cd "$out"
    "$H" lock laws --offline
    cat > policy.hdata <<EOF_POLICY
exec_v1.Policy(profiles: [("rst", Profile(image: "$PWD/rst-proxy", argv0: "rst", args: [[Any, Lit("once")], [Any, Lit("manual")], [Any, Lit("always")]],
    env: [], dirs: [("work", "$PWD")]))])
EOF_POLICY
    "$H" test laws --all --exact local/fault_rst@0/main/native --frozen -j 2 \
        --store "$store" --grant 'Exec=policy.hdata rst' \
        --grant 'Net=Connect 127.0.0.1/32 1-65535;Listen 127.0.0.1/32 0-65535'
)
```

For the `linux_arm64` selector, place the guest executable at `$out/rst-arm`,
pin QEMU AArch64 instead and prefix each policy argument list with
`Lit("-L"), Lit("/usr/aarch64-linux-gnu"), Lit("./rst-arm"),`.
