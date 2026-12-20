#!/usr/bin/env bash
set -euo pipefail
cli=$(realpath "${1:?pass the staged CLI}")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
package() {
    mkdir "$1"
    cat > "$1/hirsel.hcfg" <<MAN
pkg_v1.Package(name:"local/$1",version:"1.0.0",min_hirsel:"0.6.0",charge:ChargeV1,sources:[("lib.hirsel","laws")],dependencies:[],tests:Some(Tests(sources:[("laws.hirsel","laws")],grants:[$2],runs:[])))
MAN
    echo 'pub fn value() -> u64 { 42 }' > "$1/lib.hirsel"
    cat > "$1/laws.hirsel"
}
run() {
    local rc=0 want=$1 expect=$2
    shift 2
    echo "test --all --json $*"
    "$cli" test --all --json "$@" >result || rc=$?
    cat result
    test "$rc" = "$want"
    jq -e --argjson rc "$rc" "(.v == 2 and .command == \"test\" and .contract == \"execute\" and .exit == \$rc and has(\"exit_class\") and has(\"outcome\") and has(\"diagnostics\") and has(\"next\") and has(\"error\")) and ($expect)" result >/dev/null
}
package alpha '' <<'LAWS'
@test
fn first() { assert(value() == 42) }
@test
fn second() { assert(value() > 0) }
LAWS
package beta '' <<'LAWS'
@test
fn third() { assert(value() != 0) }
LAWS
"$cli" lock alpha
run 0 '.result.summary.passed == 2' alpha --test-cache cache
run 0 '.result.summary.cached == 2' alpha --test-cache cache
run 0 '.result.summary.passed == 2 and .result.summary.cached == 0' alpha --test-cache cache --no-cache
run 0 '.result.tests | map(.definition) == ["local/alpha@1/laws/first"]' alpha --exact local/alpha@1/laws/first
run 2 '.error != null' alpha --exact local/alpha@1/laws/absent
run 2 '.error != null' alpha --filter missing
run 2 '.error != null' alpha --grant Unknown
rm alpha/hirsel.lock
echo 'pkg_v1.Workspace(members:["alpha","beta"])' > hirsel.hcfg
"$cli" lock
run 0 '.result.summary.passed == 3 and (.result.members | length == 2)' --workspace --rerun
run 0 '.result.summary.passed == 1' --member beta
run 0 '.result.summary.passed == 1' --workspace --filter second
run 2 '.error != null' --member absent
printf '@test\nfn broken() { assert(value() == 41) }\n' >> beta/laws.hirsel
run 1 '.result.summary.failed == 1 and .error.code == "test_failed"' beta --filter broken
rm hirsel.hcfg hirsel.lock
package dirs 'ReadOnlyDir(".")' <<'LAWS'
@test
fn read(d: Dir) waits { assert(result.is_ok(host.stat(d, "proof"))) }
LAWS
touch proof
"$cli" lock dirs
run 1 '.error.message | contains("--grant Fs")' dirs
run 0 '.result.summary.passed == 1' dirs --grant Fs
package web 'Net(Connect(cidr:"127.0.0.1/32", first_port:443, last_port:443))' <<'LAWS'
@test
fn scoped_net(n: Net) { assert(value() == 42) }
LAWS
"$cli" lock web
run 1 '.error.message | contains("--grant Net")' web
run 0 '.result.summary.passed == 1' web --grant Net
package child 'Exec(policy:"child.hcfg",profiles:["worker"])' <<'LAWS'
@test
fn run_child(engine: Exec) waits {
    let launch = core.Launch(
        program: "worker", args: [], env: [], dir: "work", path: "",
        io: Streams(stdin: Discard, stdout: Discard, stderr: Discard),
    )
    let Ok(Spawned(take child, _, _, _)) = exec.spawn(engine, launch) else { fail("spawn") }
    let mut proc = take child
    let Ok(Exited(0)) = exec.wait(mut proc, Never) else { fail("wait") }
}
LAWS
cat >child.hcfg <<POLICY
exec_v1.Policy(profiles: [
    ("worker", Profile(image: "/usr/bin/true", sha256: "$(sha256sum /usr/bin/true | cut -d' ' -f1)",
        argv0: "worker", args: [[]], env: [], dirs: [("work", "$work")])),
])
POLICY
"$cli" lock child
run 1 '.error.message | contains("--grant Exec")' child
run 1 '.error.message | contains("--grant Exec")' child --grant 'Exec=child.hcfg other'
run 0 '.result.summary.passed == 1' child --grant Exec
run 0 '.result.summary.passed == 1' child --grant 'Exec=child.hcfg worker'
sed -i 's/sha256: "[0-9a-f]*"/sha256: "0000000000000000000000000000000000000000000000000000000000000000"/' child.hcfg
run 1 '.result.summary.failed == 1' child --grant Exec
package clock 'Clock' <<'LAWS'
@test
fn sample(clock: Clock) waits { assert(host.mono_ns(clock) > 0) }
LAWS
"$cli" lock clock
run 1 '.error.message | contains("--grant Clock")' clock
run 0 '.result.summary.passed == 1' clock --grant Clock
package compiler 'Compiler' <<'LAWS'
@test
fn installed(c: Compiler) waits {
    let Error(PreparedDigest) = compiler.prepared_index(c, "other", "x86_64-unknown-linux-gnu", "missing", 0, 4096) else {
        fail("unregistered digest")
    }
}
LAWS
"$cli" lock compiler
run 1 '.error.message | contains("--grant Compiler")' compiler
run 0 '.result.summary.passed == 1' compiler --grant Compiler
package scheduler 'Tasks, Stdin' <<'LAWS'
@test
fn selected(t: Tasks, input: Stdin) { assert(value() == 42) }
@test
fn plain() { assert(value() == 42) }
LAWS
"$cli" lock scheduler
run 0 '.result.summary.passed == 1' scheduler --filter plain
run 1 '.error.message | contains("--grant Tasks")' scheduler --filter selected
run 1 '.error.message | contains("--grant Stdin")' scheduler --filter selected --grant Tasks
run 0 '.result.summary.passed == 1' scheduler --filter selected --grant Tasks --grant Stdin
# Put a versioned identity prefix in a private installation. No record
# path or replacement bytes are supplied by the law.
original=$cli
kit=$(dirname "$original")
umask 077
mkdir -p private/toolchain/core-packages/prepared
cp "$original" private/hirsel
cli=$work/private/hirsel
owner=$(jq -er .driver_digest "$kit/record.json")
image=$(printf '%064x' 17)
triple=x86_64-unknown-linux-gnu
printf %s "$owner" | xxd -r -p > owner
printf %s "$triple" > triple
printf %s hirsel.prepared-library.v9 > domain
word() {
    printf '%016x' "$1" | tac -rs .. | xxd -r -p
}
{
    printf '\x09\0\0\0'
    printf %s "$image" | xxd -r -p
    cat owner
    word "${#triple}" | head -c2
    cat triple
} >record
size=$(stat -c %s record)
digest=$(
    for part in domain owner triple record; do
        word "$(stat -c %s "$part")"
        cat "$part"
    done | sha256sum | cut -d' ' -f1
)
cp record "private/toolchain/core-packages/prepared/$digest"
printf '{"version":12,"prepared":{"%s":[{"image":"%s","record":"%s"}]}}\n' \
    "$triple" "$image" "$digest" >private/toolchain/hirsel-core-toolchain.json
chmod 400 private/toolchain/hirsel-core-toolchain.json "private/toolchain/core-packages/prepared/$digest"
cat >compiler/laws.hirsel <<LAWS
@test
fn read_registered(c: Compiler) waits {
    let owner = "$owner"
    let digest = "$digest"
    let Ok(data) = compiler.prepared_index(c, owner, "$triple", digest, 0, $size) else { fail("record") }
    assert(list.len(data) == $size && data[0] == 9 && data[35] == 17)
    let Error(PreparedBytes(used, limit)) = compiler.prepared_index(c, owner, "$triple", digest, 1, $size) else {
        fail("limit")
    }
    assert(used == $((size + 1)) && limit == $size)
    let Error(PreparedDigest) = compiler.prepared_index(c, owner, "other", digest, 0, $size) else {
        fail("target")
    }
}
LAWS
run 0 '.result.summary.passed == 1' compiler --grant Compiler
chmod 600 "private/toolchain/core-packages/prepared/$digest"
printf x >> "private/toolchain/core-packages/prepared/$digest"
chmod 400 "private/toolchain/core-packages/prepared/$digest"
run 1 '.error.message | contains("invalid installed prepared record")' compiler --grant Compiler
