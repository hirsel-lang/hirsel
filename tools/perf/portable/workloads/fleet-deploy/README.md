# Fleet deployment

Run on a Linux host with cgroup v2, user systemd with delegated subgroups,
Bubblewrap, OpenSSL, Bash, GNU coreutils and Python 3. The driver uses Python to
set the cgroup delegation mark. Two-machine runs also use Python's socket module
to preserve UDP datagrams over SSH, plus systemd-socket-activate and
systemd-socket-proxyd for the bucket.

From a portable bundle containing the workload, run either row.

```bash
bash hirsel-perf/run --rows fleet-deploy/small
bash hirsel-perf/run --rows fleet-deploy/full
```

Each invocation creates fresh host, login, sealing, invitation and bucket state
inside a private network namespace. The sandbox mounts a writable compiler
cache. It never uses an external bucket. Setup builds the release driver and
packs three versions of one App. Version changes affect the answer from the
running Store transaction. All three expose the same permissions. The App has
one dedicated Place and creates none.

## Reading a receipt

The caller issues one write at a time and names the entry directly. The request ID
includes the installation so both callers can use the same catalog after drain. The operation ID on stderr marks a write ready for delivery.
Attempts that cannot open the member before the first admission count as
`before_admission`. The full row kills a host. From the kill to the first correct
answer on the other host, calls that cannot be opened count as
`unopened_after_host_loss` and as nothing else. Every other call that cannot be
opened counts as unsent. When the App answers that it is changing versions and
that the call was not applied, the caller sends the same request ID again until
the call is one second old. If the CLI reports an uncertain outcome and explicitly
offers to read it, the caller repeats the exact command on the same host with
the same request ID, within that same deadline. `retries` counts both kinds
of attempts, and the answer time covers all of them. An answer must carry the requested number and an allowed version.
Each case reads back the installation in blocks of 128. It checks every
acknowledged ID and records whether each opened write that lacked an answer
is present in `unacknowledged_readback`. Presence never counts as an answer.
A second execution appends the value again and is visible in the readback.
A failed readback invalidates the case even when both mismatch counts are zero.

Every new installation and update is one `hirsel deploy FILE.hpkg --as NAME`
command with the root that packing printed. The small row measures a new
installation, an update, a rollback to the first release, first placement of a
second installation on the empty joined host with `--node 2`, then draining the
founder. The rollback saves a plan and submits it with `hirsel op decide`. It
passes only when a write is answered by the older version and every row written
before it is still there. The second installation uses the version that last
answered a correct write on node 1. An update or rollback failure stays in the
receipt. The clock of every deployment starts at the `hirsel deploy` command, so
placement includes assembling the release. The full row updates the moved
installation from the controller while its holder is still on node 2. Then it
reopens node 1 for admission, kills only the dedicated cgroup for node 2 and
verifies recovery of the second installation on node 1. If only the moved App
reached node 2, the loss case uses it. An unavailable prerequisite fails the
row.

`time_ns` ends at the first correct write on the requested version and
destination, subject to subsequent readback. `max_gap_ns` is the longest time
between two correct answers around the event. It is null without a prior answer
or recovery. In the loss case it is the pause after the kill. `steps` are monotonic command
spans and include Fleet's own placement, drain and `op get` receipts. Nested
report times belong to those spans. The row reports the longest `max_gap_ns`
across events with prior service. Its `move_ns` is the drain to the first
verified write on the destination. Row totals count a missing or doubled ID
once per installation, even when later readbacks find it again.

The deadline for an individual answer is one second. A row fails on one unsent
call, a missing or doubled row, a wrong answer, unsuccessful operation, bad readback or more than one
percent late or failed calls. Measurements on a failed row are diagnostics. A
timeout can return the last complete case with `incomplete_after` and
`qualified: false`. The top-level kit is the SHA-256 of the executable. Resident state
counters are null because Fleet reports placement and wake reasons. It does not
expose a census of process states. Create and recovery are single observations
per run, with no scheduled delay.

## Two machines

Use an SSH controller with access to two idle test boxes. Start in a checkout
with the same shared kit on both boxes. Choose the two box names in `a` and `b`.
Both sides check the revision and executable digest. The SSH controller relays
private Unix sockets between two independent network namespaces. Latency
includes both SSH legs. The founder's standard output is the JSON receipt. Use a
fresh directory per run. The sandbox removes the disposable Fleet states on
exit. The prepared runner, three archives and SSH socket directories stay in
scratch on each box. Remove those directories after collecting receipts.

```bash
set -euo pipefail
test -n "${a:?}" && test -n "${b:?}" && test "$a" != "$b"
j=$(mktemp -d)
TAG=run
root=.cache/hirsel-scratch/fleet-deploy-$(basename "$j")
finish_fleet_run(){
    rm -rf -- "${j:?}"
}
trap finish_fleet_run EXIT
prepare_fleet_inputs(){
    local host=$1
    rsync -aq --mkpath tools/perf/ "$host:$root/pair/runner/"
    rsync -aq --mkpath core/vendor/ "$host:$root/pair/runner/vendor/"
    ssh "$host" "cd $root/pair && bash -se -- $TAG" <<'PREPARE' | tail -20
set -euo pipefail
H=$(readlink -f ~/.cache/hirsel/self-host)
echo "$(hostname) $(head -1 "$H/revision")"
mkdir -p "$1"
cp runner/portable/exec.policy "$1/"
cd runner
export HIRSEL_CACHE_DIR=$HOME/.cache/hirsel HIRSEL_MAX_JOBS=8
"$H/hirsel" build portable/workloads/fleet-deploy --release --frozen --package-store vendor --grant Tasks --grant Clock --grant Args --grant Stdout --grant Stderr --grant "Exec=portable/exec.policy shell" -o "$PWD/../$1/fleet-deploy" >../"$1"/build.log
cd "../$1"
for v in 1 2 3; do
    cp -R ../runner/portable/workloads/fleet-deploy/fixture "v$v"
    sed -i "s/const VERSION: u64 = 1$/const VERSION: u64 = $v/" "v$v/place/main.hirsel"
    "$H/hirsel" pack "v$v/app.hirsel" --frozen --package-store "$PWD/../runner/vendor" -o "v$v.hpkg" --json >"v$v.json"
done
PREPARE
}
prepare_fleet_inputs "$a" >&2 & prep=$!
prepare_fleet_inputs "$b" >&2
wait "$prep"
A=$(ssh "$a" 'mktemp -d')
B=$(ssh "$b" 'mktemp -d')
start='set -eu; cd "$1"; H=$(readlink -f ~/.cache/hirsel/self-host); cd runner; s=$(realpath "../$3"); if [[ $4 == peer ]]; then mkfifo "$2/ready"; "$s/fleet-deploy" "--hirsel-exec=portable/exec.policy shell" full "$H" "$s" "$PWD/vendor" "$4" "$2" & p=$!; timeout 35 head -1 "$2/ready"; wait "$p"; else "$s/fleet-deploy" "--hirsel-exec=portable/exec.policy shell" full "$H" "$s" "$PWD/vendor" "$4" "$2"; fi'
printf -v remote 'bash -c %q start' "$start"
mkfifo "$j/start"
ssh -n -o ExitOnForwardFailure=yes -L "$j/peer:$B/peer" -R "$B/bucket:$j/bucket" "$b" "$remote $root/pair $B $TAG peer" >"$j/start" 2>"$j/peer.log" &
service=$!
exec 6<"$j/start"
read -rt 45 ready <&6 || { tail -10 "$j/peer.log"; exit 1; }
[[ $ready == ready ]]
echo joined-link-ready >&2
rc=0
ssh -n -o ExitOnForwardFailure=yes -R "$A/peer:$j/peer" -L "$j/bucket:$A/bucket" "$a" "$remote $root/pair $A $TAG founder" >"$j/result.json" 2>"$j/founder.log" || rc=$?
cat "$j/result.json"; cat "$j/founder.log" "$j/peer.log" >&2
wait "$service" || true
exit "$rc"
```
