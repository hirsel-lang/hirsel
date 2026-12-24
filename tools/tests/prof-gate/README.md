# Linux profiler toolchain gate

Runs every command and flag of `hirsel prof` against programs whose answers are known
without it. Run the block below from the checkout root, saved as `gate.sh`:

- `bash gate.sh quick` takes about half a minute. `linux-ci` runs it on each change.
- `bash gate.sh` runs every case and prints what a capture costs. The nightly support job runs it.

`HIRSEL_BIN` names the CLI of a kit staged with the profiler, as `tools/compiler-cycle kit OUT prof`
does. The host must let the user sample a child process, which
`kernel.perf_event_paranoid=2` does.

Each case prints one line, and any `RED` or `BUSY` line fails the gate:

- `pass`: the answer agrees with the known one.
- `RED`: it doesn't, with what was found and expected.
- `BUSY`: other work left the program too little processor time for an answer. Nothing was
  checked; run the gate again on a quieter machine. A wrong time is `BUSY` only if, by
  `/proc/schedstat`, programs waited for a processor for at least as long as it is off. The
  kernel also lowers its sampling limit by itself, and a capture is `BUSY` if that refuses the
  rate the gate had chosen. The attach target reports how long it ran and waited. Too few samples
  of it are `BUSY` only if it ran for too short a time to give enough and waited for the rest.
- `gap`: this machine or this kit can't show it, so nothing was checked.

## Where the answers come from

`known` runs one loop a stated number of times in `left`, `middle` and `right`, and the gate
works out each share from those numbers. `count.c` first checks them with the processor's own
counters. Where a machine has none, the cases that need them are gaps. Other modes of `known`
sleep, allocate lists of a stated number and size, read files, exit with 3 or do nothing.
A case attaches only after `known` itself has printed that it runs, never while the script that
starts it does.
`tape`, `copy` and `residue` give known answers for the other commands.

`answers.hirsel` holds the tolerances, each with the reason for its size. If a case fails,
find the cause and leave the tolerance alone.

Shares are judged by the number of samples taken, so a machine with a low sampling ceiling is
judged less strictly. `split` must hold 99% of `before`: with 2,200 samples, at 997 a second,
the gate refuses less than 98.1%, but with 199, at 99 a second, only less than 95.2%.

In a program with one busy function, the scheduler still takes about half a percent of the time,
and chance decides how many samples fall on it. The gate allows it four deviations, but only for
the runtime's functions. One of `known` that runs no turns gets no such allowance.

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
prof=$(dirname "$h")/toolchain/libexec/hirsel/prof
[ -x "$prof" ] || { echo "no profiler at $prof: stage a kit with tools/compiler-cycle kit OUT prof" >&2; exit 64; }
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
# The build of a program that reads outside its folder names the digest to approve.
approved() {
  said=$("$@" 2>&1) && return
  printf '%s\n' "$said" >&2
  digest=$(printf '%s\n' "$said" | sed -n 's/.*--approve \(sha256:[0-9a-f]*\).*/\1/p')
  [ -n "$digest" ] && printf '%s\n' "$digest" > known.approve && "$@" --approve "$digest"
}
(
  cd "$work"
  approved "$h" build known --frozen --release --prof-markers -o known.bin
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
ln -s "$prof" "$work/prof"
cat > "$work/pinned" <<EOF
#!/bin/sh
# Leaves the kernel's sampling limit, which may have dropped since \`ceiling\` was chosen.
taskset -c $(taskset -cp $$ | sed 's/.*[^0-9]//') "$h" "\$@"
code=\$?
cat /proc/sys/kernel/perf_event_max_sample_rate > limit
exit \$code
EOF
printf '#!/bin/sh\nexec "%s" "$@" 3> guest.out 4> guest.err\n' "$h" > "$work/reply"
cat > "$work/timed" <<EOF
#!/bin/sh
# Leaves how many nanoseconds programs waited for a processor meanwhile, beside the capture.
waited() { awk '/^cpu/ { n += \$9 } END { printf "%.0f\n", n }' /proc/schedstat; }
from=\$(waited)
"$h" "\$@"
code=\$?
to=\$(waited)
for word; do
  [ "\$last" != --out ] || awk -v a="\$from" -v b="\$to" 'BEGIN { printf "%.0f\n", b - a }' > "\$word.waited"
  last=\$word
done
exit \$code
EOF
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
names=known,count,pinned,reply,timed,waiting,alone,hirsel,prof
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
timed $(realpath /bin/sh) timed
waiting $(realpath /bin/sh) waiting
alone $(realpath /bin/sh) alone
slow $(realpath /bin/sh) slow
hirsel $h
prof $prof
workload $work/workload
EOF
  echo '])'
} > "$policy"
"$h" build "$d" --frozen --grant Args --grant "Exec=$policy $names" --dir "$work" --grant Clock --grant Stdout -o "$scratch/gate"
"$scratch/gate" "--hirsel-exec=$policy $names" $mode
```

The command prints the scratch path. On a Mac, use the [Mac check](#mac-check). Keep `run.hprof` and `mem.hprof`
for the [target checks](../../prof/README.md#release-kits). Each invocation uses a
fresh directory because the profiler refuses to overwrite a capture.

## Mac check

`mac` runs every command of `hirsel prof` on a Mac. Run the block below there from the checkout
root, saved as `mac-gate.sh`:

- `bash mac-gate.sh KIT` checks an installed kit, the folder that holds `hirsel` and `toolchain`.
  [Bootstrap](../../self-hosting/bootstrap.md) says how to make one with the profiler.
- `PROF=PROGRAM` names a profiler to use in place of the kit's own: a changed one, or for a kit
  without one. The CLI starts only its own, so with `PROF` the cases run the program directly.
- `LINUX=DIR` names a copy of the scratch folder that a full run of the gate left on Linux, made
  with a kit of the same version. The cases that only read a capture run on it again. Without
  it they are gaps, because a Mac can't record tasks or times of day.

The answers come from `known`, as they do on Linux. Apple's `dwarfdump`, from Xcode's command
line tools, names the sampled addresses. Some cases press Ctrl-C during a capture, one ends
`hirsel test` by SIGTERM, and some expect a refusal. The `gap` lines at the end say what a Mac
can't do yet and why. A command of `prof --help` with no case fails.

```bash
set -eu
kit=$(cd "$1" && pwd)
h=$kit/hirsel
# The only place that knows where the profiler is.
prof=${PROF:-$kit/toolchain/libexec/hirsel/prof}
[ -x "$prof" ] || { echo "no profiler at $prof: name one with PROF" >&2; exit 64; }
d=tools/tests/prof-gate
mkdir -p target
scratch=$(mktemp -d target/prof-gate-XXXXXX)
work=$(cd "$scratch" && pwd -P)
trap 'rm -rf "$work"' EXIT
export HIRSEL_CACHE_DIR=$work/cache HIRSEL_MAX_JOBS=${HIRSEL_MAX_JOBS:-4}
cp -R "$d/known" "$d/residue/kernel.hirsel" "$work/"
cp "$d/residue/inputs.json" "$work/residue.json"
# A program that its own user could rewrite is refused.
cp "$prof" "$work/prof"
chmod 0555 "$work/prof"
if [ -n "${PROF:-}" ]; then
  # As the installed command starts its own profiler, apart from the two that it runs itself.
  printf 'case $2 in builds|residue|--help) exec "%s" "$@" ;; esac\nshift\nexec "%s" --cli "%s" "$@"\n' "$h" "$prof" "$h" > "$work/kit"
else
  printf 'exec "%s" "$@"\n' "$h" > "$work/kit"
fi
if [ -n "${LINUX:-}" ]; then
  cp -R "$LINUX" "$work/linux"
  cp "$work/kit" "$work/linux/kit"
  # The cases write these again, and an export never replaces a file.
  rm -f "$work"/linux/*.{folded,pprof,html}
fi
# The build of a program that reads outside its folder names the digest to approve.
approved() {
  said=$("$@" 2>&1) && return
  printf '%s\n' "$said" >&2
  digest=$(printf '%s\n' "$said" | sed -n 's/.*--approve \(sha256:[0-9a-f]*\).*/\1/p')
  [ -n "$digest" ] && "$@" --approve "$digest"
}
(
  cd "$work"
  approved "$h" build known --frozen --release -o known.bin
  cp known.bin.dSYM/Contents/Resources/DWARF/known.bin known.sym
  # macOS samples a program only when it is signed for that.
  echo '<plist version="1.0"><dict><key>com.apple.security.get-task-allow</key><true/></dict></plist>' > allow.plist
  cp known.bin allowed.bin
  codesign -s - -f --entitlements allow.plist allowed.bin
  printf 'echo $$\nexec ./allowed.bin "$@"\n' > allowed
  HIRSEL_MEMORY_REPORT=points ./known.bin lists
  ln -s /etc/hosts out.hprof
  id=$(dwarfdump --uuid known.bin | awk '{ gsub("-", ""); print tolower($2) }')
  pc=$(dwarfdump --debug-info known.sym | awk '/main\/left"/ { f = 1 } f && /low_pc/ { gsub("[()]", "", $2); print $2; exit }')
  # A return address at the start of a function would belong to the one before.
  printf 'stack backtrace:\nexecutable uuid: %s load bias: 0x0\n   0: 0x%x\n' "$id" $((pc + 16)) > panic.txt
  report() {
    echo "{\"v\":$1,\"command\":\"build\",\"result\":{\"native\":{\"reused\":0},\"phases\":[{\"name\":\"check\",\"ns\":$2}],\"reachable\":{\"bodies\":$3},\"rechecked\":$3}}"
  }
  report 2 160000000 400 > large.json
  report 2 10000000 100 > small.json
  report 1 10000000 100 > old.json
  # Two tests that run for some seconds, and end by themselves if nothing else ends them.
  "$h" new slow > /dev/null
  for n in one two; do
    printf '@test\nfn gate_slow_%s() {\n    let mut x = 1u64\n    for i in 0u64 .. 20000000000 {\n        x = int.wrapping_mul(x, 6364136223846793005)\n    }\n    assert(x != 0)\n}\n' $n
  done > slow/tests.hirsel
  printf 'exec "%s" "$@"\n' "$h" > cli
)
names=kit,allowed,prof,dwarfdump,vmmap,pgrep,cli,lsof,ls
run='[("HOME",Fixed("'$HOME'")), ("PATH",Fixed("/usr/bin:/bin")), ("HIRSEL_CACHE_DIR",Fixed("'$HIRSEL_CACHE_DIR'")), ("HIRSEL_MAX_JOBS",Fixed("'$HIRSEL_MAX_JOBS'"))]'
{
  echo 'exec_v1.Policy(profiles: ['
  while read -r name image script; do
    echo "  (\"$name\", Profile(image: \"$image\", argv0: \"$image\", args: [[${script:+Lit(\"$script\"), }Rest]], env: $run, dirs: [(\"work\", \"$work\")${LINUX:+, (\"linux\", \"$work/linux\")}])),"
  done <<EOF
kit /bin/sh kit
allowed /bin/sh allowed
prof $work/prof
dwarfdump /usr/bin/dwarfdump
vmmap /usr/bin/vmmap
pgrep /usr/bin/pgrep
cli /bin/sh cli
lsof /usr/sbin/lsof
ls /bin/ls
EOF
  echo '])'
} > "$scratch/exec.hdata"
"$h" build "$d" --frozen --grant Args --grant "Exec=$scratch/exec.hdata $names" --dir "$work" --grant Clock --grant Stdout -o "$scratch/gate"
"$scratch/gate" "--hirsel-exec=$scratch/exec.hdata $names" mac
```
