# Linux profiler toolchain gate

Runs every command and flag of `hirsel prof` against programs whose answers are known
without it. Run the block below from the checkout root, saved as `gate.sh`:

- `bash gate.sh quick` takes about half a minute. `linux-ci` runs it on each change.
- `bash gate.sh` runs every case and prints what a capture costs. The nightly support job runs it.

`HIRSEL_BIN` names the staged CLI. The host must let the user sample a child process, which
`kernel.perf_event_paranoid=2` does.

Each case prints one line, and any `RED` or `BUSY` line fails the gate:

- `pass`: the answer agrees with the known one.
- `RED`: it doesn't, with what was found and expected.
- `BUSY`: other work left the program too little processor time for an answer. Nothing was
  checked; run the gate again on a quieter machine.
- `gap`: this machine or this kit can't show it, so nothing was checked.

## Where the answers come from

`known` runs one loop a stated number of times in `left`, `middle` and `right`, and the gate
works out each share from those numbers. `count.c` first checks them with the processor's own
counters. Where a machine has none, the cases that need them are gaps. Other modes of `known`
sleep, allocate lists of a stated number and size, read files, exit with 3 or do nothing.
`tape`, `copy` and `residue` give known answers for the other commands.

`answers.hirsel` holds the tolerances, each with the reason for its size. If a case fails,
find the cause and leave the tolerance alone.

`cases.hirsel` is the table. `prof --help` lists the commands, flags and choices, and one with
no case fails the gate. To add a case, state the command and what its report must say.

Before the gate trusts itself, it hands its own checks a swapped capture, a wrong winner, a
reversed comparison and a capture of another program. All of them must fail.

## Other checks

The full run also profiles three marker builds of `spin`: one compiled from empty caches, one
restored from that builder's disk, and one another user restored from a signed remote
cache. The build reports must show that each restored build took every member from its
own tier, and all three must have the same image and name `spin` in their captures.

It then samples a launch with 201 threads and an 80,000-row function, and has ten readers
open one capture.

Every reader must name the capture that `summary` names: the same image digest,
build ID, start, sample count and producer. The attach and thread captures must
carry the SHA-256 of the program that ran. A report fails the gate when it has no
success status, lacks full symbols or the expected function, counts a lost sample,
event or allocation record, or has no rows where the workload must leave some.

```bash
set -eu
h=$(realpath "${HIRSEL_BIN:-target/release-prof/hirsel}")
mode=${1:-}
export HIRSEL_CACHE_DIR=${HIRSEL_CACHE_DIR:-$HOME/.cache/hirsel} HIRSEL_MAX_JOBS=${HIRSEL_MAX_JOBS:-2}
d=tools/tests/prof-gate
# Equal work costs equal cycles only on one kind of core.
fast=/sys/devices/cpu_core/cpus
slow=/sys/devices/cpu_atom/cpus
[ ! -r $fast ] || taskset -cp "$(cat $fast)" $$ > /dev/null
mkdir -p target
scratch=$(mktemp -d target/prof-gate-XXXXXX)
work="$PWD/$scratch"
echo "$work"
cp -R "$d/known" "$d/stored" "$d/spin" "$d/alloc" "$d/copy" "$work/"
cp "$d/residue/kernel.hirsel" "$work/"
cp "$d/residue/inputs.json" "$work/residue.json"
cp -R core/vendor "$work/vendor"
(
  cd "$work"
  "$h" build known --frozen --release --prof-markers -o known.bin
  "$h" build stored --frozen --release --report-frames --package-store vendor -o stored.bin
  id=$(readelf -n known.bin | awk '/Build ID/ { print $3 }')
  cp ".build-id/${id:0:2}/${id:2}.debug" known.debug
  # A copy of the program with the debug file of another one where its own belongs.
  other=$(readelf -n stored.bin | awk '/Build ID/ { print $3 }')
  mkdir -p "copied/.build-id/${id:0:2}"
  cp known.bin copied/
  cp ".build-id/${other:0:2}/${other:2}.debug" "copied/.build-id/${id:0:2}/${id:2}.debug"
  HIRSEL_MEMORY_REPORT=points ./known.bin lists
  # The address where `left` loads its own multiplier, which no other function uses.
  pc=$(objdump -d known.bin | awk '/5851f42d4c957f2d|#0x7f2d/ { sub(":", "", $1); print $1; exit }')
  printf 'stack backtrace:\nexecutable build-id: %s load bias: 0x0\n   0: 0x%s\n' "$id" "$pc" > panic.txt
)
HIRSEL_REPLAY_STATE="$work/state" "$h" run "$d/tape" --frozen --record "$work/known.tape"
cc -O2 "$d/count.c" -o "$work/count"
ln -s "$(dirname "$h")/toolchain/libexec/hirsel/prof" "$work/prof"
printf '#!/bin/sh\nexec taskset -c %s "%s" "$@"\n' "$(taskset -cp $$ | sed 's/.*[^0-9]//')" "$h" > "$work/pinned"
printf '#!/bin/sh\nexec "%s" "$@" 3> guest.out 4> guest.err\n' "$h" > "$work/reply"
printf '#!/bin/sh\necho $$\nexec ./known.bin "$@"\n' > "$work/waiting"
printf '#!/bin/sh\necho $$\ncd copied\nexec ./known.bin "$@"\n' > "$work/alone"
if [ -r $slow ]; then
  printf '#!/bin/sh\nexec taskset -c %s /bin/sh "%s" "$@"\n' "$(cat $slow)" "$work/waiting" > "$work/slow"
fi
# Close to the ceiling, but no more than a stack copy a sample can keep up with.
ceiling=$(cat /proc/sys/kernel/perf_event_max_sample_rate)
echo $((ceiling > 8000 ? 7999 : ceiling - 1)) > "$work/ceiling"
# A program that its own user could rewrite is refused.
chmod 0555 "$work"/{known.bin,copied/known.bin,count}
if [ "$mode" != quick ]; then
  "$h" build "$d" --frozen --entry local/prof_gate@1/main/workload --grant ReadOnlyDir=/proc/self --grant Stdout --grant Clock -o "$scratch/workload"
  chmod 0555 "$scratch/workload"
  mkdir -p "$work"/{fresh,disk,remote} "$work"/{writer,reader}/hirsel
  { printf '\x30\x2e\x02\x01\x00\x30\x05\x06\x03\x2b\x65\x70\x04\x22\x04\x20'; head -c 32 /dev/zero; } > "$work/builder.pk8"
  configure() {
    cat > "$work/$1/hirsel/config.hdata" <<EOF
user_v1.Config(routes: [], cache: Some(Remote(url: "file://$work/depot",
  trusted: ["3b6a27bcceb6a42d62a3a8d02a6f0d73653215771de243a63ac048a18b59da29"],$2
  settings: Some(RemoteSettings(record_bytes: Some(268435456), blob_bytes: Some(1073741824), work_bytes: Some(2147483648))))))
EOF
  }
  configure writer " signing_key: Some(\"$work/builder.pk8\"),"
  configure reader ""
  markers() {
    XDG_CONFIG_HOME="$work/$1" HIRSEL_CACHE_DIR="$work/$1/cache" "$h" build "$scratch/spin" --frozen --prof-markers --json --report-phases -o "$scratch/$2/app" > "$work/$2.json"
  }
  markers writer fresh
  markers writer disk
  markers reader remote
  seq 80000 | sed 's/.*/x += &;/' > "$scratch/lines.h"
  cc -g -pthread -I "$scratch" "$d/threads.c" -o "$scratch/threads"
fi
policy="$scratch/exec.hdata"
names=known,count,pinned,reply,waiting,alone,hirsel,prof
[ "$mode" = quick ] || names=$names,workload
[ ! -r $slow ] || names=$names,slow
run='[("HOME",Fixed("'$HOME'")), ("PATH",Fixed("/usr/bin:/bin")), ("HIRSEL_CACHE_DIR",Fixed("'$HIRSEL_CACHE_DIR'")), ("HIRSEL_MAX_JOBS",Fixed("'$HIRSEL_MAX_JOBS'"))]'
{
  echo 'exec_v1.Policy(profiles: ['
  while read -r name image script; do
    case ",$names," in *",$name,"*) ;; *) continue ;; esac
    echo "  (\"$name\", Profile(image: \"$image\", argv0: \"$image\", args: [[${script:+Lit(\"$script\"), }Rest]], env: $run, dirs: [(\"work\", \"$work\")])),"
  done <<EOF
known $work/known.bin
count $work/count
pinned $(realpath /bin/sh) pinned
reply $(realpath /bin/sh) reply
waiting $(realpath /bin/sh) waiting
alone $(realpath /bin/sh) alone
slow $(realpath /bin/sh) slow
hirsel $h
prof $(dirname "$h")/toolchain/libexec/hirsel/prof
workload $work/workload
EOF
  echo '])'
} > "$policy"
"$h" build "$d" --frozen --grant Args --grant "Exec=$policy $names" --dir "$work" --grant Clock --grant Stdout -o "$scratch/gate"
"$scratch/gate" "--hirsel-exec=$policy $names" $mode
```

The command prints the scratch path. Keep `run.hprof` and `mem.hprof`
for the [target checks](../../prof/README.md#release-kits). Each invocation uses a
fresh directory because the profiler refuses to overwrite a capture.
