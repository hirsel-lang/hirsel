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
# Runs a build again with the digest its refusal names, when the program's grants need approval.
approved() {
    local said
    said=$("$@" 2>&1) && return
    printf '%s\n' "$said" >&2
    [[ $said =~ --approve\ (sha256:[0-9a-f]{64}) ]] && "$@" --approve "${BASH_REMATCH[1]}"
}

if [[ -n ${2:-} ]]; then
    server=$(realpath "$2")
else
    server="$tmp/server"
    approved hirsel build compiler/hirsel-pkg-loopback --no-debug-bundle -o "$server"
fi
if [[ ${3:-} == --install-only ]]; then
    scope=install.test
    mkdir -p "$tmp/$scope" "$tmp/client" "$tmp/config/hirsel"
    mkfifo "$tmp/$scope/ready"
    (cd "$tmp/$scope" && exec hirsel launcher run "$server" -- "$scope") >"$tmp/$scope/ready" 2>"$tmp/$scope/errors" &
    pids[$scope]=$!
    if ! read -r origin log status legal <"$tmp/$scope/ready"; then
        cat "$tmp/$scope/errors" >&2
        exit 1
    fi
    ports[$scope]=${origin##*:}
    export SSL_CERT_FILE="$tmp/$scope/ca.pem" XDG_CONFIG_HOME="$tmp/config"
    cd "$tmp/client"
    route() {
        cat >"$XDG_CONFIG_HOME/hirsel/config.hdata" <<CONFIG
user_v1.Config(routes:[Route(prefix:Global,url:"$origin",release_key:"$1",status_key:"$status",legal_key:"$(printf %s "$legal" | xxd -r -p | base64 -w0)",quorum:Preview)]${2:+,host:Some(ClientHost(registry:Some(RegistryClient($2))))})
CONFIG
    }
    cat >hirsel.hdata <<'MANIFEST'
pkg_v1.Package(name:"local/app",version:"1.0.0",min_hirsel:"0.6.0",charge:ChargeV1,sources:[("main.hirsel","main")],dependencies:[],program:Some(Program(module:Some("main"))))
MANIFEST
    echo 'pub fn main() -> Result[(), Exit] { Ok(()) }' >main.hirsel
    cp hirsel.hdata before
    untouched() {
        cmp before hirsel.hdata
        [[ ! -e hirsel.lock && ! -e packages ]]
    }
    refuse_add() {
        local expected=$1
        shift
        if "$cli" add "$@" --package-store packages >"$tmp/error" 2>&1; then
            echo "unexpected registry success" >&2
            exit 1
        fi
        grep -F "$expected" "$tmp/error" || { cat "$tmp/error" >&2; exit 1; }
        untouched
    }
    route "$status"
    refuse_add "missing checkpoint signatures" install.test/parent@1
    route "$log"
    for fault in bad-log bad-leaf redirect oversize; do
        case "$fault" in
            bad-log) why='registry Merkle root mismatch' ;;
            bad-leaf) why='does not match computed' ;;
            redirect) why='refusing redirect' ;;
            oversize) why='response too large' ;;
        esac
        touch "$tmp/$scope/$fault"
        refuse_add "$why" install.test/parent@1
        rm "$tmp/$scope/$fault"
    done
    refuse_add offline install.test/parent@1 --offline
    route "$log" "min_age_s:Some(5000000000)"
    refuse_add "5000000000-second cooldown" install.test/parent@1
    for pin in "" "install.test,$origin,$log,$status,$legal"; do
        if HIRSEL_CACHE_DIR="$tmp/cache" "$cli" pkg add --roots "$tmp/$scope/ca.pem" ${pin:+--registry "$pin"} parent install.test/parent@1 >"$tmp/error" 2>&1; then
            exit 1
        fi
        grep -F "5000000000-second cooldown" "$tmp/error" || { cat "$tmp/error" >&2; exit 1; }
        untouched
    done
    route "$log" "worker_silence:Some(1)"
    touch "$tmp/$scope/stall"
    for command in "add --package-store packages" "pkg add --roots $tmp/$scope/ca.pem parent"; do
        code=0
        HIRSEL_CACHE_DIR="$tmp/cache" timeout 30 "$cli" $command install.test/parent@1 >"$tmp/error" 2>&1 || code=$?
        [[ $code != 0 ]]
        grep -F "the server sent nothing for 1 s" "$tmp/error" || { cat "$tmp/error" >&2; exit 1; }
        untouched
    done
    rm "$tmp/$scope/stall"
    route "$log"
    refuse_add "1.2.0 is not published" install.test/parent@1.2.0
    "$cli" add install.test/parent@1 --plan --package-store packages
    untouched
    mkdir major
    cp hirsel.hdata main.hirsel major/
    (cd major && "$cli" add install.test/parent@1 --package-store packages)
    grep -Fq '1.1.0' major/hirsel.lock
    grep -Fq "$origin" major/hirsel.hdata
    "$cli" add install.test/parent@1.0.0 --package-store packages
    grep -q 'install.test/leaf@1' hirsel.lock
    grep -q '1.0.0' hirsel.lock
    printf 'pub fn main() -> Result[(), Exit] {\n    assert(parent.lib.value() == 42)\n    Ok(())\n}\n' >main.hirsel
    cp -R packages "$tmp/saved"
    cp hirsel.hdata hirsel.lock "$tmp/"
    touch "$tmp/$scope/rollback"
    if "$cli" update install.test/parent@1.1.0 --package-store packages >"$tmp/error" 2>&1; then
        exit 1
    fi
    grep -F 'registry log conflict' "$tmp/error"
    cmp hirsel.hdata "$tmp/hirsel.hdata"
    cmp hirsel.lock "$tmp/hirsel.lock"
    diff -r packages "$tmp/saved"
    rm "$tmp/$scope/rollback"
    "$cli" update install.test/parent@1.1.0 --package-store packages
    grep -q '1.1.0' hirsel.lock
    "$cli" lock --locked --package-store packages
    touch "$tmp/$scope/bad-leaf"
    if "$cli" fetch --locked --package-store fetched >"$tmp/error" 2>&1; then
        exit 1
    fi
    grep -F 'does not match computed' "$tmp/error"
    [[ ! -e fetched ]]
    rm "$tmp/$scope/bad-leaf"
    "$cli" fetch --locked --package-store fetched
    "$cli" build --locked --package-store cold --no-debug-bundle -o online
    touch "$tmp/$scope/stop"
    : >"/dev/tcp/127.0.0.1/${ports[$scope]}"
    wait "${pids[$scope]}"
    unset 'ports[$scope]'
    "$cli" build --offline --locked --package-store cold --no-debug-bundle -o offline
    "$cli" build --offline --locked --package-store fetched --no-debug-bundle -o fetched-app
    [[ -x online && -x offline && -x fetched-app ]]
    echo "registry install and offline rebuild passed"
    exit 0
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
    cp "$tmp/$scope/owner.pem" "$tmp/client/$scope.pem"
done
export XDG_CACHE_HOME="$tmp/cache"
export HOME="$tmp/home" XDG_DATA_HOME="$tmp/home/data" XDG_CONFIG_HOME="$tmp/home/config" XDG_STATE_HOME="$tmp/home/state"
mkdir -p "$XDG_CACHE_HOME" "$XDG_DATA_HOME" "$XDG_CONFIG_HOME" "$XDG_STATE_HOME"
unset HIRSEL_SIGNING_KEY HIRSEL_OWNER_KEY HIRSEL_CACHE_DIR
cd "$tmp/client"
pkg() {
    local verb=$1
    shift
    "${runner[@]}" "$cli" pkg "$verb" --roots roots.pem "${routes[@]}" "$@"
}
registry() {
    "${runner[@]}" "$cli" "$@" --roots "$tmp/client/roots.pem" "${routes[@]}" --json
}
# Writes the library SCOPE/lib at VERSION.
library() {
    local scope=$1 version=$2 description=$3 license=${4:-}
    mkdir -p "lib/$scope"
    cat >"lib/$scope/hirsel.hdata" <<MANIFEST
pkg_v1.Package(name:"$scope/lib",version:"$version",description:"$description",${license:+license:Some(\"$license\"),}min_hirsel:"0.6.0",charge:ChargeV1,sources:[("lib.hirsel","lib")],dependencies:[])
MANIFEST
    echo "pub fn version() -> String { \"$version\" }" >"lib/$scope/lib.hirsel"
}
declare -A roots
# Releases SCOPE/lib at VERSION and records its root.
submit() {
    library "$@"
    registry publish "lib/$1" --key "$1.pem" | tee submission | jq -e '
        .v == 2 and .command == "publish" and .exit == 0 and .contract == "submit"
        and .outcome == {"kind":"Committed","effect":"committed"}
        and .result.signer.role == "owner" and .error == null'
    roots[$1]=$(jq -r .result.root submission)
}
# Requires a registry command to be refused with EXIT and CODE and to change nothing.
refuse() {
    local exit=$1 code=$2 status=0
    shift 2
    registry "$@" >refused || status=$?
    cat refused
    test "$status" = "$exit"
    jq -e --arg code "$code" '.error.code == $code and .outcome.effect == "none"' refused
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
"${runner[@]}" "$cli" registry keygen stranger.pem
cp roots.pem trusted.pem
cp "$tmp/two.test/ca.pem" roots.pem
library one.test 1.0.0 first
refuse 5 registry_busy publish lib/one.test --key one.test.pem
grep -Fq "TLS verification failed" refused
mv trusted.pem roots.pem
if [[ -n ${HIRSEL_TEST_GROUP:-} ]]; then
    touch "$tmp/one.test/redirect-post"
    refuse 5 registry_busy publish lib/one.test --key one.test.pem
    rm "$tmp/one.test/redirect-post"
fi
refuse 3 registry_role publish lib/one.test --key stranger.pem
touch "$tmp/one.test/forge"
refuse 3 registry_authority publish lib/one.test --key one.test.pem
grep -Fq 'the proof does not match the intent' "$tmp/one.test/errors"
rm "$tmp/one.test/forge"
touch "$tmp/one.test/tamper"
refuse 3 registry_check_failed publish lib/one.test --key one.test.pem
rm "$tmp/one.test/tamper"
registry publish lib/one.test --key one.test.pem --dry-run |
    jq -e '.outcome == {"kind":"Planned","effect":"none"} and .contract == "plan"'
touch "$tmp/one.test/lose"
submit one.test 1.0.0 first
rm "$tmp/one.test/lose"
submit two.test 1.0.0 first
registry publish lib/one.test --key one.test.pem |
    jq -e --arg root "${roots[one.test]}" '.outcome == {"kind":"Unchanged","effect":"none"} and .result.root == $root'
echo '// replacement' >>lib/one.test/lib.hirsel
refuse 3 registry_label_conflict publish lib/one.test --key one.test.pem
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
    grep -Fq "${roots[$scope]}" hirsel.hdata
    grep -Fq "${roots[$scope]}" hirsel.lock
    submit "$scope" 1.1.0 second MIT
done
pkg upgrade
for scope in one.test two.test; do
    grep -Fq "${roots[$scope]}" hirsel.hdata
    grep -Fq "${roots[$scope]}" hirsel.lock
done
pkg verify
pkg audit --json | jq -e '.v == 2 and .command == "pkg audit" and .exit == 0 and .outcome.kind == "Observed"
    and (.result.message | contains("one.test/lib@1 1.1.0 license MIT\n"))'
for scope in one.test two.test; do
    submit "$scope" 2.0.0 third
done
cp hirsel.lock original
cp hirsel.hdata old
reject 'no eligible release' upgrade --major one@2.0.0 two@2.0.1
cmp old hirsel.hdata
cmp original hirsel.lock
pkg upgrade --major one@2.0.0 two@2.0.0
for scope in one.test two.test; do
    grep -Fq "${roots[$scope]}" hirsel.hdata
    grep -Fq "${roots[$scope]}" hirsel.lock
    grep -Fq "$scope/lib@2" hirsel.lock
    if grep -Fq "$scope/lib@1" hirsel.lock; then exit 1; fi
done
pkg audit
cp hirsel.lock pinned
cp hirsel.hdata upgraded
directory=(--registry-origin "https://127.0.0.1:${ports[one.test]}" --roots roots.pem --json)
card() {
    jq -nc --arg version "$1" '{root:"sha256:aa",identity:"one.test/lib@2",version:$version,status:"active",
        official:false,description:"third",license:null,authority:{verdict:"kinds",kinds:["Net"]},
        modules:["lib"],exports_count:1,top_exports:["pub fn version()"],install:"hirsel add one.test/lib@2"}'
}
echo "[$(card 2.0.0)]" >"$tmp/one.test/search.json"
card 2.0.0 >"$tmp/one.test/info.json"
if [[ -z ${HIRSEL_TEST_GROUP:-} ]]; then
    "${runner[@]}" "$cli" search version --registry "${directory[@]}" | jq -e '
        .exit == 0 and .result.sources.registry.release_head == "7 root"
        and .result.registry[0].identity == "one.test/lib@2" and .next[1].argv[-1] == "Net"'
    "${runner[@]}" "$cli" info one.test/lib@2/2.0.0 "${directory[@]}" | jq -e '.exit == 0'
    # A card for another release is not an answer.
    if "${runner[@]}" "$cli" info one.test/lib@2/2.0.1 "${directory[@]}" >refused; then exit 1; fi
    jq -e '.exit == 75 and .error.code == "network"' refused
    rm "$tmp/one.test/info.json"
    if "${runner[@]}" "$cli" info one.test/lib@2/2.0.0 "${directory[@]}" >refused; then exit 1; fi
    jq -e '.exit == 1 and .error.code == "missing_file"' refused
fi
retire=(registry retire one.test/lib@2.0.0 --reason deprecated -m "use another")
refuse 3 registry_role "${retire[@]}" --key stranger.pem
touch "$tmp/one.test/lose"
registry "${retire[@]}" --key one.test.pem | jq -e --arg root "${roots[one.test]}" '
    .command == "registry retire" and .exit == 0 and .outcome.effect == "committed"
    and .result.root == $root and .result.event == "1"'
rm "$tmp/one.test/lose"
registry registry scope one.test | jq -e --arg root "${roots[one.test]}" '
    .contract == "read" and .result.scope.proof.channel == "https"
    and ([.result.packages[].root] | index($root) != null)'
reject 'no eligible release' add fresh one.test/lib@2.0.0
pkg verify
cmp pinned hirsel.lock
cmp upgraded hirsel.hdata
reject 'one.test/lib@2 2.0.0 retired' audit
# Requires a registry command to commit.
commit() {
    registry registry "$@" | tee committed | jq -e '.exit == 0 and .outcome == {"kind":"Committed","effect":"committed"}'
}
refuse 3 registry_role registry reinstate one.test/lib@2.0.0 --key stranger.pem
commit reinstate one.test/lib@2.0.0 --key one.test.pem
pkg audit
cat >osv.json <<'OSV'
{"id":"ONE-1","modified":"2023-11-14T00:00:00Z","affected":[{"versions":["2.0.0"],"package":{"name":"one.test/lib","ecosystem":"Hirsel"}}]}
OSV
refuse 3 registry_role registry advise one.test/lib@2.0.0 --osv osv.json --key stranger.pem
commit advise one.test/lib@2.0.0 --osv osv.json --key one.test.pem
reject 'one.test/lib@2 2.0.0 ONE-1' audit
commit advise one.test/lib@2.0.0 --withdraw ONE-1 --key one.test.pem
pkg audit
refuse 3 registry_authority registry takedown one.test/lib@2.0.0 --reason order --key one.test.pem

ssh-keygen -q -t ed25519 -N '' -C '' -f team
team=$(ssh-keygen -lf team.pub | cut -d' ' -f2)
owner=$(jq -r .result.signer.fingerprint committed)
mkdir -p -m 700 "$XDG_DATA_HOME/hirsel/keys"
cp stranger.pem "$XDG_DATA_HOME/hirsel/keys/one.test"
refuse 3 registry_role registry grant one.test team.pub --role publisher --yes
cp one.test.pem "$XDG_DATA_HOME/hirsel/keys/one.test"
refuse 4 needs_yes registry grant one.test team.pub --role publisher
commit grant one.test team.pub --role publisher --yes
library one.test 2.1.0 fourth
registry publish lib/one.test --key team | jq -e '.exit == 0 and .result.signer.role == "publisher"'
registry registry watch one.test --expect "$owner" | jq -e --arg team "$team" '
    [.result.scopes[0].events[] | select(.unexpected) | [.signer, .fields.version]] == [[$team, "2.1.0"]]'
registry registry watch one.test --expect "$owner" | jq -e '.result.scopes[0].events == []'
commit revoke one.test "$team" --yes
library one.test 2.2.0 fifth
refuse 3 registry_role publish lib/one.test --key team
echo '[{"scope":"one.test"}]' >"$tmp/one.test/hints.json"
echo '[]' >"$tmp/two.test/hints.json"
registry registry whoami | jq -e --arg owner "$owner" '.exit == 0 and any(.result.signers[];
    .fingerprint == $owner and .scopes[0].name == "one.test" and .scopes[0].grant.role == "owner")'
rm "$tmp/one.test/hints.json"
refuse 3 registry_invalid registry whoami
if [[ -n ${HIRSEL_TEST_GROUP:-} ]]; then
    for scope in one.test two.test; do
        trace="$tmp/$scope/transport.log"
        grep -Fq 'origin GET anonymous 302 /next/' "$trace"
        grep -Fq 'asset GET no-credentials chunked ' "$trace"
        cat "$trace"
    done
fi
echo 'PASS signed publish, tamper, immutability, add, mixed upgrade, advisory, clean audit, lost reply, retirement, reinstatement, takedown refusal, grants, watch, whoami, scope report, locked verification'
