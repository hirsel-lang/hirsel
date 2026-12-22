# Linux profiler toolchain gate

Run from the checkout root with a staged CLI and permission to sample a
child process. The workload reads its PID from its own proc directory.
The driver checks CPU samples from attach, a launch with 201 threads and an
80,000-row function, ten readers against a spin capture, a self diff, the HTML
view, pprof and folded exports, and allocation estimates with a sampling rate of
one. The threaded program also reports one event, so its capture carries the
timeline check.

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
cp -R "$d/spin" "$d/alloc" "$work/"
"$h" build "$d" --frozen --entry local/prof_gate@1/main/workload --grant ReadOnlyDir=/proc/self --grant Stdout --grant Clock -o "$scratch/workload"
chmod 0555 "$scratch/workload"
seq 80000 | sed 's/.*/x += &;/' > "$scratch/lines.h"
cc -g -pthread -I "$scratch" "$d/threads.c" -o "$scratch/threads"
policy="$scratch/exec.hdata"
cat > "$policy" <<EOF
exec_v1.Policy(profiles: [
  ("hirsel", Profile(image: "$h", argv0: "$h",
    args: [[Lit("prof"), Rest]], env: [("HOME",Fixed("$HOME")), ("PATH",Fixed("/usr/bin:/bin")), ("HIRSEL_CACHE_DIR",Fixed("$HIRSEL_CACHE_DIR"))], dirs: [("work", "$work")])),
  ("workload", Profile(image: "$work/workload", argv0: "workload",
    args: [[]], env: [], dirs: [("work", "$work")]))])
EOF
"$h" build "$d" --frozen --grant "Exec=$policy hirsel,workload" --dir "$work" --grant Clock --grant Stderr -o "$scratch/gate"
"$scratch/gate" "--hirsel-exec=$policy hirsel,workload"
```

The command prints the scratch path. Keep `run.hprof` and `mem.hprof`
for the [target checks](../../prof/README.md#release-kits). Each invocation uses a
fresh directory because the profiler refuses to overwrite a capture.
