# Box timing lease

`hirsel-perf-lease` takes the timing lease on a measurement box for the perf
controller. It runs only under the system unit `hirsel-perf-lease.service`.
The unit runs it as the unprivileged `hirsel-perf-lease` user, because the Exec
helper refuses to run as root. `50-hirsel-perf-lease.rules` lets that user
start and stop `kiln-executor.service` and `hirsel-perf-measure@*.service`
and nothing else. Reading unit state needs no authorization.

The SSH entry (`hirsel-perf-entry ROLE`) runs as the box user. Its `kit` role
writes one chunk of a staged kit below `spool/kits`. Its `probe` and
`receive` roles write a probe or measure request into
`/var/lib/hirsel-perf-lease/spool`, then hold a lock on its `.alive` file while
they wait. The path unit sees the request and starts the service, which
handles one request per run:

- A measure request must name this box and its class (from
  `/var/lib/hirsel-perf-lease/box`: `host NAME`, `class CLASS`, `pmu hybrid`
  or `pmu portable`), a kit family (Store, AWFY, runtime or systems) and the uploaded kit's manifest digest and commit. Before taking the lock the service copies the upload into
  `kits/DIGEST`, checks every file against the manifest, makes the images
  read-only executables and removes older kits. A bad request or kit is
  refused without touching the executor.

- A box has one role, set by its class. On a build host (a class ending in `-build`,
  such as `i9-build`) the service only tries rows: it runs every requested row once,
  untimed, while the unit `hirsel-perf-measure@dry-run-lock` shares `box.lock` with other
  work, records the rows that passed in `kits/DIGEST.dry` and defers. It never takes
  the exclusive lock and refuses a probe. The controller sends every request to a
  build host first, so a row that fails costs no exclusive window.
- On a timing host the service waits up to 1,200 s for its turn at `box.lock`. The unit
  `hirsel-perf-measure@window-turn` takes `box.turnstile` exclusively and keeps it until the
  restore is done. Other lockers must pass the same turnstile first. If the turn does not
  come, the service defers, leaves the executor alone, and the controller asks again.
  It opens the lock read-only and never creates, renames or unlinks it.
- It requires `kiln-executor.service` to be active. It records the drain in
  `/var/lib/hirsel-perf-lease/drained`, then stops the unit, which is
  NativeLink's own drain.
- It measures only when the unit is inactive, `kiln.slice/kiln-executor.slice`
  has no live job cgroup, load1 is below 1, and the unit's activation
  timestamp has not changed.
- In a measure window each Store or runtime row runs once as `hirsel-perf-measure@LEASE-N`, a
  oneshot unit that runs `perf stat` over the kit image as
  `hirsel-perf-lease`, pinned to CPU 4 in the box's `hirsel_perf.slice`
  reservation (`system.slice` excludes that CPU), with `CAP_PERFMON` as its only
  capability. The capability comes from systemd, outside the Exec helper, and
  no sysctl changes. A reopen row first runs its load step and stops it with
  SIGKILL once it prints `DURABLE`. Each row's `workload`, `response.json`,
  `counts` and `report` go back in one `ok:` frame with its sha256 and length,
  followed by the restore record; the controller ingests them as
  `run store --evidence` does.
- An AWFY row runs as several such units, one per step: an input the harness must
  refuse, the counted run (`cpuinfo`, `stdout`, `counts`), and the same run under
  GNU time for its own peak RSS (`time`). `awfy/size/original-14` runs all 14
  workloads and, once each verifies, `/usr/bin/strip` (`verified`,
  `stripped_bytes`). Every row returns the harness's sha256 as `image`.
- A Wire or Place load row runs a server (CPUs 4 and 6) and its client (CPUs 12
  and 14) as two such units: once under GNU time for latency and CPU, then for one
  second under `strace -c`, which only counts socket calls.
- The window ends when it is measured, when the entry process ends, on the
  2,300 s `RuntimeMaxSec` watchdog, or on a crash. In every case
  `ExecStopPost` restarts the drained units in reverse order and checks that
  they are active. It then confirms the lock is released and writes the reply.
- If a restore fails, it writes `/var/lib/hirsel-perf-lease/quarantine`, and
  every later window is refused until an operator removes that file.

A non-interactive SSH session does not signal the entry when the connection
drops: the entry notices only when it writes its reply. A lost client
therefore leaves the window running until it is measured or the watchdog
fires. The executor is restored either way.

## Install

The launcher accepts an Exec approval only when it repeats the build's grant
string, so build with `Exec=exec.policy systemctl,chmod` from a directory holding
`exec.policy`, and start the binary from `/etc/hirsel-perf-lease`. The build
also records the toolchain's absolute `hirsel-exec-helper` path. Build with a
toolchain copy at `/usr/local/lib/hirsel-perf-lease/kit` and install that
helper, owned by root, at the same path on the box.

The Exec helper runs an image by descriptor, which the uutils multicall
`chmod` refuses, so the policy names GNU `/usr/bin/gnuchmod` (Ubuntu's
`gnu-coreutils`).

On the controller, from the repository root:

```
locks=<the host's lock directory>
k=/usr/local/lib/hirsel-perf-lease/kit
sudo install -d -o "$USER" -m 0755 "$k" && cp -a ~/.cache/hirsel/self-host/. "$k/"
cp deploy/box-lease/exec.policy exec.policy
"$k/hirsel" build tools/perf/cli --package-store core/vendor --frozen --release --entry local/perf_cli@1/boxlease/main \
  --grant "ReadOnlyDir=$locks" --dir /var/lib/hirsel-perf-lease \
  --grant ReadOnlyDir=/sys/fs/cgroup --grant ReadOnlyDir=/proc \
  --grant Stdout --grant Stderr --grant Tasks --grant Clock \
  --grant "Exec=exec.policy systemctl,chmod" -o target/hirsel-perf-lease
rm exec.policy
"$k/hirsel" build tools/perf/cli --package-store core/vendor --frozen --release --entry local/perf_cli@1/entry/main \
  --grant Stdin --grant Stdout --grant Stderr \
  --dir /var/lib/hirsel-perf-lease/spool --grant Clock -o target/hirsel-perf-entry
```

On the box, as the operator, with the binaries, the helper (`$k/toolchain/runtime/linux-x86_64/<digest>/hirsel-exec-helper`)
and this directory's files copied over:

```
sudo useradd --system --no-create-home --home-dir /var/lib/hirsel-perf-lease \
  --shell /usr/sbin/nologin --gid ops hirsel-perf-lease
sudo install -d -o root -g root -m 0755 /etc/hirsel-perf-lease
sudo install -d -o hirsel-perf-lease -g ops -m 0755 /var/lib/hirsel-perf-lease
sudo install -d -o hirsel-perf-lease -g ops -m 2770 /var/lib/hirsel-perf-lease/spool /var/lib/hirsel-perf-lease/spool/kits
sudo install -d -o hirsel-perf-lease -g ops -m 0755 /var/lib/hirsel-perf-lease/kits /var/lib/hirsel-perf-lease/runs
# On a build host, `class i9-build`.
printf 'host <deployed host id>\nclass i9\npmu hybrid\n' | sudo install -o root -g root -m 0644 /dev/stdin /var/lib/hirsel-perf-lease/box
sudo ln -sfn <the host's lock directory>/box.lock /var/lib/hirsel-perf-lease/box.lock
sudo ln -sfn <the host's lock directory>/box.turnstile /var/lib/hirsel-perf-lease/box.turnstile
sudo install -d -o root -g root -m 0755 /usr/local/lib/hirsel-perf-lease/kit/toolchain/runtime/linux-x86_64/<digest>
sudo install -o root -g root -m 0755 hirsel-exec-helper /usr/local/lib/hirsel-perf-lease/kit/toolchain/runtime/linux-x86_64/<digest>/
sudo install -o root -g root -m 0644 exec.policy /etc/hirsel-perf-lease/exec.policy
sudo install -o root -g root -m 0755 hirsel-perf-lease /usr/local/sbin/hirsel-perf-lease
sudo install -o root -g root -m 0644 50-hirsel-perf-lease.rules /etc/polkit-1/rules.d/
sudo install -o root -g root -m 0644 hirsel-perf-lease.service hirsel-perf-lease.path hirsel-perf-measure@.service /etc/systemd/system/
sudo systemctl daemon-reload && sudo systemctl enable --now hirsel-perf-lease.path
install -m 0555 hirsel-perf-entry ~/.local/bin/hirsel-perf-entry
```

A deployment host whose `remote` names a `kits` program also builds the
controller's kits, so the controller compiles nothing. Install `hirsel-perf` on
that host as on a controller, with its own data directory and no
`deployment.json`, and put this program at the named path:

```
#!/bin/sh
set -eu
cd "$HOME/.local/share/hirsel-perf-native"
why=$(bin/hirsel-perf "--hirsel-exec=exec.policy git,systemctl,ssh,boat,tar,compiler-cycle,toolchain,elf-census,store-stage" \
  kit "$1" --commit "$2" 2>&1) || { printf '%s\n' "$why" | grep -v '^exec: '; exit 1; }
exec tar -czf - -C "kits/$2" "$1" "$1.inputs"
```

The controller checks every file of the kit it receives, and refuses one built
from other inputs than its own `hirsel-perf` names. After an update that changes
a kit recipe, install it on both hosts. `hirsel-perf bundle` runs on the build
host too.

Ten failed starts in five minutes trip the unit's start limit, which also
stops the path unit. After fixing the cause, run
`sudo systemctl reset-failed hirsel-perf-lease.service hirsel-perf-lease.path`
and start the path unit again.

To clear a quarantine, first confirm that `kiln-executor.service` is active
and registered, then run `sudo rm /var/lib/hirsel-perf-lease/quarantine`.
