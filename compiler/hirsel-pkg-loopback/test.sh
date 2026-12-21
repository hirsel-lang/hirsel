#!/usr/bin/env bash
# Run from the repository root with the generated compiler data modules present.
set -euo pipefail
tmp=$(mktemp -d "${TMPDIR:-/tmp}/pkg-loopback.XXXXXXXX")
declare -A ports pids mirrors controls
proxy=$(realpath tools/self-hosting/transport-mirror.test.mjs)
routes=()
cli=$(realpath "${1:?expected a prepared hirsel executable}")
runner=()
if [[ ${3:-} == --qemu ]]; then runner=(qemu-aarch64-static); fi
cleanup() {
    local scope failed=0
    for scope in "${!ports[@]}"; do
        touch "$tmp/$scope/stop"
        : >"/dev/tcp/127.0.0.1/${ports[$scope]}" || true
        wait "${pids[$scope]}" || { cat "$tmp/$scope/errors" >&2; failed=1; }
    done
    for scope in "${!mirrors[@]}"; do
        echo stop >&"${controls[$scope]}"
        wait "${mirrors[$scope]}" || failed=1
    done
    rm -rf -- "$tmp"
    return "$failed"
}
trap cleanup EXIT

if [[ -n ${2:-} ]]; then
    server=$(realpath "$2")
else
    server="$tmp/server"
    hirsel build compiler/hirsel-pkg-loopback --no-debug-bundle -o "$server"
fi
mkdir "$tmp/client"
for scope in one.test two.test; do
    mkdir "$tmp/$scope"
    mkfifo "$tmp/$scope/ready"
    advertised=()
    if [[ -n ${HIRSEL_TEST_GROUP:-} ]]; then
        (cd "$tmp/$scope" && openssl req -x509 -newkey ed25519 -nodes -days 1 -subj /CN=mirror \
            -addext subjectAltName=IP:127.0.0.1 -addext basicConstraints=critical,CA:FALSE \
            -keyout server.key -out roots.pem)
        mkfifo "$tmp/$scope/control" "$tmp/$scope/port"
        exec {control}<>"$tmp/$scope/control"
        controls[$scope]=$control
        (cd "$tmp/$scope" && exec node "$proxy") <&"$control" >"$tmp/$scope/port" &
        mirrors[$scope]=$!
        read -r proxy_port <"$tmp/$scope/port"
        advertised=("$proxy_port")
    fi
    (cd "$tmp/$scope" && exec hirsel launcher run "$server" -- "$scope" "${advertised[@]}") >"$tmp/$scope/ready" 2>"$tmp/$scope/errors" &
    pids[$scope]=$!
    if ! read -r origin log status legal <"$tmp/$scope/ready"; then
        cat "$tmp/$scope/errors" >&2
        exit 1
    fi
    ports[$scope]=${origin##*:}
    if [[ -n ${HIRSEL_TEST_GROUP:-} ]]; then
        echo "$origin" >"$tmp/$scope/backend"
        origin="https://127.0.0.1:$proxy_port"
        cat "$tmp/$scope/roots.pem" >>"$tmp/client/roots.pem"
    else
        cat "$tmp/$scope/ca.pem" >>"$tmp/client/roots.pem"
    fi
    routes+=(--registry "$scope,$origin,$log,$status,$legal")
    cp "$tmp/$scope/seed" "$tmp/client/$scope.seed"
    for minor in 0 1 2; do
        cp "$tmp/$scope/$minor.hpkg" "$tmp/client/$scope-$minor.hpkg"
    done
done
cd "$tmp/client"
pkg() {
    local verb=$1
    shift
    "${runner[@]}" "$cli" pkg "$verb" --roots roots.pem "${routes[@]}" "$@"
}
submit() {
    pkg "$@" --json | tee "$tmp/submission" | jq -e --arg command "pkg $1" '
        .v == 2 and .command == $command and .exit == 0 and .contract == "submit"
        and .outcome == {"kind":"Applied","effect":"committed"}
        and .result.message == "verified registry inclusion\n" and .error == null'
    cat "$tmp/submission"
}
reject() {
    local expected=$1
    shift
    if pkg "$@" >"$tmp/result" 2>&1; then
        echo "unexpected success for $*" >&2
        exit 1
    else
        local status=$?
        if [[ $1 == audit ]]; then test "$status" = 2; else test "$status" = 1; fi
    fi
    cat "$tmp/result"
    grep -Fq "$expected" "$tmp/result"
}
cat >hirsel.hdata <<'MANIFEST'
pkg_v1.Package(name:"local/app",version:"1.0.0",min_hirsel:"0.6.0",charge:ChargeV1,sources:[("main.hirsel","main")],dependencies:[])
MANIFEST
echo 'pub fn value() -> u64 { 1 }' >main.hirsel
cp hirsel.hdata before
cp roots.pem trusted.pem
cp "$tmp/two.test/ca.pem" roots.pem
reject "TLS verification failed" publish 1 one.test.seed one.test-0.hpkg first
mv trusted.pem roots.pem
if [[ -n ${HIRSEL_TEST_GROUP:-} ]]; then
    touch "$tmp/one.test/redirect-post"
    reject 'refusing mutation redirect' publish 1 one.test.seed one.test-0.hpkg first
    rm "$tmp/one.test/redirect-post"
fi
touch "$tmp/one.test/forge"
reject 'HTTP 400' publish 1 one.test.seed one.test-0.hpkg first
grep -Fq 'POST /v1/submit: authority' "$tmp/one.test/errors"
rm "$tmp/one.test/forge"
touch "$tmp/one.test/tamper"
reject 'HTTP 400' publish 1 one.test.seed one.test-0.hpkg first
cat "$tmp/one.test/errors"
grep -Fq 'does not match computed' "$tmp/one.test/errors"
rm "$tmp/one.test/tamper"
for scope in one.test two.test; do
    submit publish 1 "$scope.seed" "$scope-0.hpkg" first
done
reject 'HTTP 400' publish 1 one.test.seed one.test-0.hpkg replacement
grep -Fq 'conflicting registry release' "$tmp/one.test/errors"
touch "$tmp/one.test/bad-signature"
reject "invalid checkpoint signature" add one one.test/lib@1.0.0
rm "$tmp/one.test/bad-signature"
touch "$tmp/one.test/corrupt"
reject 'does not match computed' add one one.test/lib@1.0.0
cmp before hirsel.hdata
test ! -e hirsel.lock
rm "$tmp/one.test/corrupt"
mkdir shorthand
cp hirsel.hdata main.hirsel roots.pem shorthand/
(cd shorthand && pkg add one.test/lib@1.0.0 --json | jq -e '.v == 2 and .exit == 0 and .outcome.kind == "Applied"' && pkg verify)
pkg add one one.test/lib@1.0.0
pkg add two two.test/lib@1.0.0
pkg verify --json | grep -F '"v":2,"command":"pkg verify","contract":"read","exit":0'
reject '"code":"audit_findings"' audit --json
jq -e '.v == 2 and .exit == 2 and .error.code == "audit_findings" and .outcome.effect == "none"' "$tmp/result"
reject 'one.test/lib@1 1.0.0 TEST-001 license unknown' audit
for scope in one.test two.test; do
    grep -Fq "$(cat "$tmp/$scope/0.root")" hirsel.hdata
    grep -Fq "$(cat "$tmp/$scope/0.root")" hirsel.lock
    submit publish 1 "$scope.seed" "$scope-1.hpkg" second MIT
done
pkg upgrade
for scope in one.test two.test; do
    grep -Fq "$(cat "$tmp/$scope/1.root")" hirsel.hdata
    grep -Fq "$(cat "$tmp/$scope/1.root")" hirsel.lock
done
pkg verify
pkg audit --json | jq -e '.v == 2 and .command == "pkg audit" and .exit == 0 and .outcome.kind == "Observed"
    and (.result.message | contains("one.test/lib@1 1.1.0 license MIT\n"))'
for scope in one.test two.test; do
    submit publish 1 "$scope.seed" "$scope-2.hpkg" third
done
cp hirsel.lock original
cp hirsel.hdata old
reject 'no eligible release' upgrade --major one@2.0.0 two@2.0.1
cmp old hirsel.hdata
cmp original hirsel.lock
pkg upgrade --major one@2.0.0 two@2.0.0
for scope in one.test two.test; do
    grep -Fq "$(cat "$tmp/$scope/2.root")" hirsel.hdata
    grep -Fq "$(cat "$tmp/$scope/2.root")" hirsel.lock
    grep -Fq "$scope/lib@2" hirsel.lock
    if grep -Fq "$scope/lib@1" hirsel.lock; then exit 1; fi
done
pkg audit
cp hirsel.lock pinned
cp hirsel.hdata upgraded
submit yank 1 one.test.seed one.test/lib@2 "$(cat "$tmp/one.test/2.root")" deprecated retired
reject 'no eligible release' add fresh one.test/lib@2.0.0
pkg verify
cmp pinned hirsel.lock
cmp upgraded hirsel.hdata
reject 'one.test/lib@2 2.0.0 retired' audit
if [[ -n ${HIRSEL_TEST_GROUP:-} ]]; then
    for scope in one.test two.test; do
        trace="$tmp/$scope/transport.log"
        grep -Fq 'origin GET anonymous 302 /next/' "$trace"
        grep -Fq 'asset GET no-credentials chunked ' "$trace"
        cat "$trace"
    done
fi
echo 'PASS signed publish, tamper, immutability, add, mixed upgrade, advisory, clean audit, yank, locked verification'
