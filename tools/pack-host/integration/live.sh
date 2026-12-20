#!/usr/bin/env bash
# Run after staging both native packages and pinning the self-host compiler.
set -euo pipefail
H="${HIRSEL:-$HOME/.hirsel/bin/hirsel}"
root="$(cd "$(dirname "$0")/.." && pwd)"
scratch="$(mktemp -d)"
trap 'rm -rf -- "$scratch"' EXIT
"$H" build "$root/host" --runtime "$root/.build/ordinary.a" --frozen --backend cranelift --cc /usr/bin/cc -o "$scratch/pack-host"
cd "$scratch"
unset PACK_HOST_EXEC_HELPER_FD PACK_HOST_DEV_FD
expect_status() {
    local expected="$1" actual=0
    shift
    "$@" >stdout.log 2>stderr.log || actual=$?
    if [[ $actual != "$expected" ]]; then
        cat stdout.log stderr.log >&2
        echo "Expected $expected, got $actual for $*" >&2
        exit 1
    fi
}
mkdir child lib fixture pinned
cat >child/hirsel.hcfg <<'CFG'
pkg_v1.Package(name:"local/child",version:"1.0.0",min_hirsel:"0.6.0",charge:ChargeV1,sources:[("main.hirsel","main")],dependencies:[],program:Some(Program(module:Some("main"),grants:Some([Dir(".")]))))
CFG
cat >child/main.hirsel <<'SRC'
pub fn main(argv: Args, d: Dir) -> Result[(), Exit] waits {
    let Some(a) = args.get(argv,0) else { return Error(Exit(status:42)) }
    let mut f = host.open(d,"seen",CreateNew) ?=> |_| Exit(status:41)
    let _ = host.write(mut f,string.as_bytes(a)) ?=> |_| Exit(status:40)
    Error(Exit(status:23))
}
SRC
"$H" build child --cc /usr/bin/cc --runtime "$root/.build/ordinary.a" -o child-bin --backend cranelift
echo 'host_v1.Host(registry_readiness: Some(RegistryReadiness(enabled:Some(true))))' >host.hcfg
expect_status 23 ./pack-host launcher run ./child-bin -- --hirsel-registry-host-settings=host.hcfg
grep -Fxq -- '--registry-readiness-flight=1000,65536,60000' seen
chmod 600 child-bin
expect_status 1 ./pack-host launcher run child-bin
grep -q 'executable mode' stderr.log
echo 'host_v1.ResidentSession(host:ResidentHost(compiler:Some(ResidentCompiler(resident:Some(ResidentSettings(idle_exit:Some(5)))))))' >serve.hcfg
expect_status 2 ./pack-host serve --settings serve.hcfg --set host.compiler.resident.idle_exit=8
printf 'session v1\nrequest check 25\npub fn a() -> u64 { 42 }\nrequest check 25\npub fn a() -> u64 { 42 }\n' >session
expect_status 0 ./pack-host serve --settings serve.hcfg <session
grep -q '"request":1,"checked":1' stdout.log
grep -q '"request":2,"checked":0,"reused":1' stdout.log
echo 'pkg_v1.Package(name:"local/leaf",version:"1.0.0",min_hirsel:"0.6.0",charge:ChargeV1,sources:[("lib.hirsel","leaf")],dependencies:[])' >lib/hirsel.hcfg
echo 'pub fn value() -> u64 { 7 }' >lib/lib.hirsel
expect_status 0 ./pack-host pack lib -o one.hpkg --json
grep -q '"contract":"execute"' stdout.log
expect_status 2 ./pack-host pack lib -o one.hpkg --json
"$H" pack lib -o reference.hpkg --json >reference.json
cmp one.hpkg reference.hpkg
"$H" prepare-closure one.hpkg -o unpack --max-bytes 1048576 --max-packages 1
cat >fixture/hirsel.hcfg <<'CFG'
pkg_v1.Package(name:"local/fixture",version:"1.0.0",min_hirsel:"0.6.0",charge:ChargeV1,sources:[("main.hirsel","main")],dependencies:[("std",Toolchain(package:"std",major:1,authority:[]))],program:Some(Program(module:Some("main"),grants:Some([Dir(".")]))))
CFG
# Use the exact same chunk boundaries as the truncation and corruption laws.
sed '/^@test/,$d' "$root/host/tests/recording.hirsel" >fixture/main.hirsel
cat >>fixture/main.hirsel <<'SRC'
pub fn main(d:Dir) -> Result[(),Exit] waits {
    result.unwrap(std.file.replace(d,"test.tape",fixture(true,[10,0,0,0,0,0])))
    Ok(())
}
SRC
"$H" build fixture --backend cranelift --cc /usr/bin/cc --runtime "$root/.build/ordinary.a" -o tape-fixture
./tape-fixture
expect_status 0 ./pack-host tape verify test.tape --json
grep -q '"kind":"Consistent"' stdout.log
expect_status 2 ./pack-host tape inspect test.tape --out refused
expect_status 2 ./pack-host tape prune test.tape --out refused
test ! -e refused
expect_status 0 ./pack-host tape inspect test.tape --include-credentials --out details
"$H" tape inspect test.tape --include-credentials --out reference-details
cmp details reference-details
expect_status 0 ./pack-host tape prune test.tape --out out.tape --keep-last-epochs 1 --json
grep -q '"blobs_dropped":1' stdout.log
"$H" tape prune test.tape --out reference.tape --keep-last-epochs 1
cmp out.tape reference.tape
"$H" tape verify out.tape --json >verified
grep -q '"verdict":"Consistent"' verified
printf x >>out.tape
expect_status 2 ./pack-host tape verify out.tape --json
expect_status 0 ./pack-host build --show-settings --json
grep -q '"output_kind":"exe"' stdout.log
expect_status 0 ./pack-host settings describe launch
test -s stdout.log
id=0123456789abcdef0123456789abcdef
cat >plan <<PLAN
{"v":2,"exit":0,"contract":"plan","outcome":{"kind":"Planned","effect":"none"},"command":"deploy","operation":{"id":"host/$id/$id"},"result":{"domain":"hirsel.host.deploy.plan.v2","plan_digest":"$id$id"}}
PLAN
expect_status 0 ./pack-host op inspect @plan --json
grep -q '"Observed"' stdout.log
echo 'pkg_v1.Workspace(members:[],toolchain:Some(ToolchainPin(request:"pre",release:"1.0.0-pre.2",record_sha256:"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")))' >pinned/hirsel.hcfg
cd pinned
XDG_CACHE_HOME=/absolute/cache XDG_STATE_HOME=relative ../pack-host toolchain show --json >selection
grep -q '"cache":"/absolute/cache"' selection
grep -Fq "\"state\":\"$HOME/.local/state\"" selection
echo 'pack-host live smoke passed'
