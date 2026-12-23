# Linux profiler toolchain gate

Run from the checkout root with a staged CLI and permission to sample a
child process. The workload reads its PID from its own proc directory.
The driver checks CPU samples from attach, a launch with 201 threads and an
80,000-row function, ten readers against a spin capture, a self diff, the HTML
view, pprof and folded exports, and allocation estimates with a sampling rate of
one. The threaded program also reports one event, so its capture carries the
timeline check. Every thread stays on one CPU for two sampling periods, and the timed copy
run lasts long enough to be sampled. The nightly support job runs the block below.

It first profiles three marker builds of `spin`: one compiled from empty caches, one
restored from that builder's disk, and one another user restored from a signed remote
cache. The build reports must show that each restored build took every member from its
own tier, and all three must have the same image and name `spin` in their captures.

Every reader must name the capture that `summary` names: the same image digest,
build ID, start, sample count and producer. The attach and thread captures must
carry the SHA-256 of the program that ran. A report fails the gate when it has no
success status, lacks full symbols or the expected function, counts a lost sample,
event or allocation record, or has no rows where the workload must leave some.

```bash
set -eu
h=$(realpath "${HIRSEL_BIN:-target/release-prof/hirsel}")
export HIRSEL_CACHE_DIR=${HIRSEL_CACHE_DIR:-$HOME/.cache/hirsel}
d=tools/tests/prof-gate
mkdir -p target
scratch=$(mktemp -d target/prof-gate-XXXXXX)
work="$PWD/$scratch"
echo "$work"
cp -R "$d/spin" "$d/alloc" "$d/copy" "$work/"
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
policy="$scratch/exec.hdata"
cat > "$policy" <<EOF
exec_v1.Policy(profiles: [
  ("hirsel", Profile(image: "$h", argv0: "$h",
    args: [[Lit("prof"), Rest]], env: [("HOME",Fixed("$HOME")), ("PATH",Fixed("/usr/bin:/bin")), ("HIRSEL_CACHE_DIR",Fixed("$HIRSEL_CACHE_DIR"))], dirs: [("work", "$work")])),
  ("prof", Profile(image: "$(dirname "$h")/toolchain/libexec/hirsel/prof", argv0: "prof",
    args: [[Lit("exec"), Rest]], env: [("HOME",Fixed("$HOME")), ("PATH",Fixed("/usr/bin:/bin"))], dirs: [("work", "$work")])),
  ("workload", Profile(image: "$work/workload", argv0: "workload",
    args: [[]], env: [], dirs: [("work", "$work")]))])
EOF
"$h" build "$d" --frozen --grant "Exec=$policy hirsel,prof,workload" --dir "$work" --grant Clock --grant Stderr -o "$scratch/gate"
"$scratch/gate" "--hirsel-exec=$policy hirsel,prof,workload"
```

The command prints the scratch path. Keep `run.hprof` and `mem.hprof`
for the [target checks](../../prof/README.md#release-kits). Each invocation uses a
fresh directory because the profiler refuses to overwrite a capture.
