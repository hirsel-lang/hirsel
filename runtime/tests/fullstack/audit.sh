#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
here=$(dirname "$(realpath "$0")")
: "${out:?}" "${cli:?}" "${kits:?}" "${build:?}" "${direct:?}" "${builder:?}" "${qemu:?}"
. "$here/audit-common.sh"
cd "$out"
mkdir audit
bash "$here/audit-cli.sh" "$cli" audit/native-cli
arm=$kits/linux-arm64
audit_file "$arm/hirsel" static audit/arm64-cli
audit_file "$arm/toolchain/launcher-shell" static audit/arm64-launcher
audit_slots "$arm/hirsel" audit/arm64-cli.nm 0x800000 audit/arm64-cli
audit_slots "$arm/toolchain/launcher-shell" audit/arm64-launcher.nm 0x400000 audit/arm64-launcher
for arch in x86_64 arm64; do
    target=$kits/linux-$arch
    lib=$target/lib/libhirsel_core_rt.a
    audit_file "$lib" archive "audit/$arch-rt"
    nm -g --defined-only -j "$lib" | sort >"audit/$arch-rt.exports"
    sort -cu "audit/$arch-rt.exports"
    cmp "$build/libhirsel_rt_linux_$arch.exports" "audit/$arch-rt.exports"
    test "$(wc -l <"audit/$arch-rt.exports")" = 599
    pq=$target/lib/libhirsel_pq_linux_$arch.a
    audit_file "$pq" archive "audit/$arch-pq"
    test ! -s "audit/$arch-pq.imports"
    nm -g --defined-only -j "$pq" | sort >"audit/$arch-pq.exports"
    test "$(wc -l <"audit/$arch-pq.exports")" = 10
    sort -m "audit/$arch-"{rt,pq}.exports | sort -cu
    echo "$arch 599 runtime exports, 10 PQ exports"
    helper=helper
    if [[ $arch == arm64 ]]; then helper=subject; fi
    cmp "$target"/runtime/*/*/hirsel-exec-helper "$arch/$helper"
    cmp "$target/libexec/hirsel/hirsel-precompile" "$arch/child/validate"
    for image in "$helper" child/worker child/validate recover cross; do
        audit_file "$arch/$image" static "audit/$arch-${image##*/}"
    done
done
cmp audit/{x86_64,arm64}-rt.exports
cmp audit/{x86_64,arm64}-pq.exports
audit_file host.a archive audit/host
audit_file "$direct/runtime.a" archive audit/direct
for f in client guest guest-arm; do
    audit_file "$f" static "audit/${f##*/}"
done
for f in network "$builder" compiler/emit; do
    audit_file "$f" dynamic "audit/${f##*/}"
done
audit_file "$direct/tls" dynamic audit/tls
cmp arm64/child/emulator "$qemu"
audit_file arm64/child/emulator emulator audit/qemu
audit_file "$direct/peer" oracle audit/oracle
count=$(cut -d' ' -f1 audit/{,native-cli/}sha256 | sort -u | wc -l)
echo "audited $count distinct images and archives"
