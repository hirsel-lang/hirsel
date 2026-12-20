#!/usr/bin/env bash
# Qualify the actual tool pairs, using a disposable local trust root.
set -euo pipefail
export LC_ALL=C
umask 077
linux=$(realpath "${1:?pass Linux x86-64 build}")
arm=$(realpath "${2:?pass Linux ARM64 build}")
mac=$(realpath "${3:?pass Darwin ARM64 build}")
qemu=$(command -v "${QEMU_AARCH64:-qemu-aarch64-static}")
commit=$(git rev-parse HEAD)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
tag=v2.3.4
forbidden='rust_eh_personality|__rust_(alloc|dealloc)|core::panicking|std::rt::|_RN.*hirsel_core_rt|lib(ssl|crypto|curl|sqlite3|node)\.|(^|[^a-zA-Z])_?(SSL_|EVP_|OPENSSL_|curl_easy_|sqlite3_|node_module_register)'
audit() {
    local tool=$1 host=$2
    test -x "$tool"
    if [[ $host == aarch64-apple-darwin ]]; then
        file -b "$tool" | grep -q '^Mach-O 64-bit arm64 executable'
        llvm-objdump-21 --macho --dylibs-used "$tool" >link
        test "$(awk 'NR>1 {print $1}' link)" = /usr/lib/libSystem.B.dylib
    else
        readelf -Whld "$tool" >link
        case "$host" in
            aarch64-*) grep -q 'Machine:.*AArch64' link ;;
            x86_64-*) grep -q 'Machine:.*X86-64' link ;;
        esac
        if grep -E 'NEEDED|INTERP' link; then exit 1; fi
    fi
    llvm-nm-21 -a "$tool" >symbols
    test -s symbols
    strings -a "$tool" >literals
    if grep -E "$forbidden" symbols literals; then exit 1; fi
    echo "$host ${tool##*/} linkage and symbols passed"
}
archive() {
    local dir=$1 host=$2 name=hirsel-$tag-$2.tar.gz
    audit "$dir/hirsel-sdk-dist" "$host"
    audit "$dir/hirsel-release" "$host"
    tar -C "$dir" -czf "$name" hirsel-sdk-dist hirsel-release
    sha256sum "$name" >>SHA256SUMS
    jq -cn --arg host "$host" --arg name "$name" --argjson size "$(stat -c %s "$name")" \
        --arg sha "$(tail -1 SHA256SUMS | cut -d' ' -f1)" \
        '{host:$host,name:$name,size:$size,sha256:$sha,targets:[$host],assets:[]}' >>hosts
}
archive "$mac" aarch64-apple-darwin
archive "$arm" aarch64-unknown-linux-gnu
archive "$linux" x86_64-unknown-linux-gnu
jq -csj --arg tag "$tag" --arg commit "$commit" --arg sums "$(sha256sum SHA256SUMS | cut -d' ' -f1)" \
    '{schema:3,tag:$tag,class:"stable",commit:$commit,published_at:1766000000,sums_sha256:$sums,hosts:.}' hosts >payload
pin=$(sha256sum payload | cut -d' ' -f1)
for arch in x86_64 arm64; do
    run=()
    dir=$linux
    peer=$arm
    verify=("$qemu")
    if [[ $arch == arm64 ]]; then
        run=("$qemu")
        dir=$arm
        peer=$linux
        verify=()
    fi
    key=keys-$arch
    anchor=$("${run[@]}" "$dir/hirsel-sdk-dist" dist test-keys "$key" stable)
    [[ $anchor =~ ^[0-9a-f]{64}$ ]]
    printf %s "$anchor" | xxd -r -p >root.bin
    trust=("$PWD/root.bin" "$PWD/$key/keys.json")
    "${run[@]}" "$dir/hirsel-release" sign-record "${trust[@]}" "$PWD/$key/record.der" "$tag" "$PWD/payload" >signed
    inspect=("${verify[@]}" "$peer/hirsel-release" inspect-record "${trust[@]}" "$tag")
    "${inspect[@]}" "$PWD/signed" | jq -e --arg pin "$pin" '.record_sha256==$pin' >/dev/null
    jq -cj --arg sig "$(head -c 64 /dev/zero | base64 -w0)" '.signature=$sig' signed >tampered
    rc=0
    "${inspect[@]}" "$PWD/tampered" >out 2>err || rc=$?
    test "$rc" = 1
    grep -q 'invalid release record' err
    echo "$arch signed, peer verified and rejected tampering"
done
while read -r sha name; do
    host=${name#hirsel-$tag-}
    "$linux/hirsel-release" verify-archive "${trust[@]}" "$tag" "$pin" "$PWD/signed" "${host%.tar.gz}" "$PWD/$name" |
        jq -e --arg sha "$sha" '.sha256==$sha' >/dev/null
done <SHA256SUMS
echo "All three signed archives verified"
