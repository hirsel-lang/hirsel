# Box lease

`hirsel-perf-lease` runs rows on a measurement box for the perf controller. It
takes no host lock and stops no other service, so other work may share the box. It runs only under the system unit `hirsel-perf-lease.service`.
The unit runs it as the unprivileged `hirsel-perf-lease` user, because the Exec
helper refuses to run as root. `50-hirsel-perf-lease.rules` lets that user
start and stop `hirsel-perf-measure@*.service` and `hirsel-perf-clock.service`
and nothing else.

The SSH entry (`hirsel-perf-entry ROLE`) runs as the box user. Its `kit` role
writes one chunk of a staged kit below `spool/kits`. Its `probe` and
`receive` roles write a probe or measure request into
`/var/lib/hirsel-perf-lease/spool`, then hold a lock on its `.alive` file while
they wait. The path unit sees the request and starts the service, which
handles one request per run:

- A measure request must name this box and its class (from
  `/var/lib/hirsel-perf-lease/box`: `host NAME`, `class CLASS`, `pmu hybrid`
  or `pmu portable`), a kit family (Store, AWFY, runtime, compile, systems, network, flows, synth, regress, packets, pair or portable) and the uploaded kit's manifest digest and commit. The service copies the upload into
  `kits/DIGEST`, checks every file against the manifest, makes the images
  read-only executables and removes older kits. A bad request or kit is
  refused before any row runs.

- A box has one role, set by its class. On a build host (a class ending in `-build`,
  such as `i9-build`) the service only tries rows: it runs every requested row once,
  untimed, records the rows that passed in `kits/DIGEST.dry` and defers. It refuses a
  probe. The controller sends every request to a build host first, so a row that fails
  costs a timing host nothing.
- On a timing host each Store or runtime row runs once as `hirsel-perf-measure@LEASE-N`, a
  oneshot unit that runs `perf stat` over the kit image as
  `hirsel-perf-lease`, pinned to CPU 4 in the box's `hirsel_perf.slice`
  reservation (`system.slice` excludes that CPU), with `CAP_PERFMON` as its only
  capability. The capability comes from systemd, outside the Exec helper, and
  no sysctl changes. A reopen row first runs its load step and stops it with
  SIGKILL once it prints `DURABLE`. Each row's `workload`, `response.json`,
  `counts` and `report` go back in one `ok:` frame with its sha256 and length,
  followed by the time they took; the controller ingests them as
  `run store --evidence` does.
- An AWFY row runs as several such units, one per step: an input the harness must
  refuse, the counted run (`cpuinfo`, `stdout`, `counts`), and the same run under
  GNU time for its own peak RSS (`time`). `awfy/size/original-14` runs all 14
  workloads and, once each verifies, `/usr/bin/strip` (`verified`,
  `stripped_bytes`). Every row returns the harness's sha256 as `image`.
- A compile row runs several such units in one run folder: `tar` for the commit's
  toolchain, `tar` for its compiler sources, then one release build of
  `hirsel-compiler`, which alone is counted (`response.json`, `counts`, `rss`,
  `cpuinfo`). Once it has ended, the lease reads the compiler it left for its sizes
  (`artifact`) and for what each section and function holds (`contents`). One job runs on CPU 4 and four jobs on CPUs 4, 6, 8 and 10. An edit row
  first builds once, uncounted, changes one message in the sources, and must reuse units.
- A Wire, Place, QUIC or UDP load row runs a server (CPUs 4 and 6) and its client (CPUs 12
  and 14) as two such units: once under GNU time for latency and CPU, then for one
  second under `strace -c`, which only counts socket calls. A QUIC or UDP server never
  leaves by itself, so a third unit runs `/usr/bin/kill -TERM` on it once its client has.
- A synthetic row runs the Hirsel image and its rustc twin as separate units: an
  untimed check of each, whose decision streams must be equal, then a balanced
  Hirsel, Rust, Rust, Hirsel set of timed batches and, for a caller or framing row, of
  timed operations (`window`, `cpuinfo`).
- A traced regression row runs its probe once for time and once under `strace`
  (`probe`, `trace`, `cpuinfo`). A call the traced window must not make fails the row.
- A TLS, crypto or zstd pair row runs the kit's `pair` twice in one run folder: timed
  samples, then the allocation pass (`banner`, `time.csv`, `alloc.csv`).
- The portable rows of one workload are one request: `tar` unpacks the kit's bundle, then
  one unit runs its `run` for all of them (`cpuinfo`, `result.json`). The programs it starts
  have no capability, so a row with counters needs a box whose
  `kernel.perf_event_paranoid` lets a plain user count. The box also needs `gcc`, `git`
  and `libz.so.1`.
- With the line `clock fixed` in the box identity, a timing host runs the rows at a
  fixed CPU clock: every governor at `performance` and turbo off. The lease starts
  `hirsel-perf-clock.service` before the rows and stops it before it answers. If the clock
  cannot be fixed, or does not read as it did before once it is put back, the request fails.
  systemd also stops that unit when the lease service is killed or runs out of time. The
  original settings stay in `/run/hirsel-perf-clock/original` until they are back, so the
  next reservation repairs what an interrupted one left. Without the line nothing changes.
- Each row's folder also names the clock state it ran in (`clock`, such as
  `powersave/turbo-on`). The controller keeps readings at any other state than that one as
  series of their own, so they start without a limit.
- A request ends when its rows are measured, when the entry process ends or on the
  1,100 s `RuntimeMaxSec`.

A non-interactive SSH session does not signal the entry when the connection
drops: the entry notices only when it writes its reply. A lost client
therefore leaves the rows running until they are measured or the limit ends them.

## Install

The launcher accepts an Exec approval only when it repeats the build's grant
string, so build with `Exec=exec.policy systemctl,chmod` from a directory holding
`exec.policy`, and start the binary from `/etc/hirsel-perf-lease`. The binary
carries its Exec helper, so the box needs no toolchain.

The Exec helper runs an image by descriptor, which the uutils multicall
`chmod` refuses, so the policy names GNU `/usr/bin/gnuchmod` (Ubuntu's
`gnu-coreutils`).

On the controller, from the repository root:

```
k=~/.cache/hirsel/self-host
cp deploy/box-lease/exec.policy exec.policy
"$k/hirsel" build tools/perf/cli --package-store core/vendor --frozen --release --entry local/perf_cli@1/boxlease/main \
  --dir /var/lib/hirsel-perf-lease --grant ReadOnlyDir=/proc \
  --grant ReadOnlyDir=/sys/devices/system/cpu \
  --grant Stdout --grant Stderr --grant Tasks --grant Clock \
  --grant "Exec=exec.policy systemctl,chmod" -o target/hirsel-perf-lease
rm exec.policy
"$k/hirsel" build tools/perf/cli --package-store core/vendor --frozen --release --entry local/perf_cli@1/entry/main \
  --grant Stdin --grant Stdout --grant Stderr \
  --dir /var/lib/hirsel-perf-lease/spool --grant Clock -o target/hirsel-perf-entry
"$k/hirsel" build tools/perf/cli --package-store core/vendor --frozen --release --entry local/perf_cli@1/boxclock/main \
  --grant Stderr --dir /sys/devices/system/cpu --dir /run/hirsel-perf-clock -o target/hirsel-perf-clock
```

On the box, as the operator, with the binaries and this directory's files copied over:

```
sudo useradd --system --no-create-home --home-dir /var/lib/hirsel-perf-lease \
  --shell /usr/sbin/nologin --gid ops hirsel-perf-lease
sudo install -d -o root -g root -m 0755 /etc/hirsel-perf-lease
sudo install -d -o hirsel-perf-lease -g ops -m 0755 /var/lib/hirsel-perf-lease
sudo install -d -o hirsel-perf-lease -g ops -m 2770 /var/lib/hirsel-perf-lease/spool /var/lib/hirsel-perf-lease/spool/kits
sudo install -d -o hirsel-perf-lease -g ops -m 0755 /var/lib/hirsel-perf-lease/kits /var/lib/hirsel-perf-lease/runs
# On a build host, `class i9-build`.
printf 'host <deployed host id>\nclass i9\npmu hybrid\n' | sudo install -o root -g root -m 0644 /dev/stdin /var/lib/hirsel-perf-lease/box
sudo install -o root -g root -m 0644 exec.policy /etc/hirsel-perf-lease/exec.policy
sudo install -o root -g root -m 0755 hirsel-perf-lease /usr/local/sbin/hirsel-perf-lease
sudo install -o root -g root -m 0644 50-hirsel-perf-lease.rules /etc/polkit-1/rules.d/
sudo install -o root -g root -m 0644 hirsel-perf-lease.service hirsel-perf-lease.path hirsel-perf-measure@.service /etc/systemd/system/
sudo systemctl daemon-reload && sudo systemctl enable --now hirsel-perf-lease.path
install -m 0555 hirsel-perf-entry ~/.local/bin/hirsel-perf-entry
```

To fix the CPU clock on this box, also install the clock's program and unit, then add the
setting. It takes effect with the next request:

```
sudo install -o root -g root -m 0755 hirsel-perf-clock /usr/local/sbin/hirsel-perf-clock
sudo install -o root -g root -m 0644 hirsel-perf-clock.service /etc/systemd/system/
sudo systemctl daemon-reload
echo 'clock fixed' | sudo tee -a /var/lib/hirsel-perf-lease/box
```

To stop fixing it, remove that line.

A deployment host whose `remote` names a `kits` program also builds the
controller's kits, so the controller compiles nothing. Install `hirsel-perf` on
that host as on a controller, with its own data directory and no
`deployment.json`, and put this program at the named path:

```
#!/bin/sh
set -eu
cd "$HOME/.local/share/hirsel-perf-native"
why=$(bin/hirsel-perf "--hirsel-exec=exec.policy git,systemctl,ssh,boat,tar,compiler-cycle,toolchain,elf-census,store-stage,rustc,make" \
  kit "$1" --commit "$2" 2>&1) || { printf '%s\n' "$why" | grep -v '^exec: '; exit 1; }
exec tar -czf - -C "kits/$2" "$1" "$1.inputs"
```

The exec policy that an install writes names each enabled `remote` host, the
fixed ssh options and the program to run there, so `hirsel-perf` can reach no
other host. Install it again after adding, enabling or changing a `remote` host.

The controller checks every file of the kit it receives, and refuses one built
from other inputs than its own `hirsel-perf` names. The compiler in
`install-kit` is one of them, so a kit is used again only while the compiler it
came from is installed. After an update that changes a kit recipe or that
compiler, install the same version and compiler on both hosts. `hirsel-perf
bundle` runs on the build host too.

Two hundred starts in five minutes trip the unit's start limit, which also
stops the path unit. After fixing the cause, run
`sudo systemctl reset-failed hirsel-perf-lease.service hirsel-perf-lease.path`
and start the path unit again.
