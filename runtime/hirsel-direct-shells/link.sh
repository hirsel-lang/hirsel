#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
d=$(realpath "${1:?build directory}")
here=$(dirname "$(realpath "$0")")
arch=${2:-x86_64}
cc=cc
runner=()
link_flags=()
if [[ $arch == aarch64 ]]; then
    cc=aarch64-linux-gnu-gcc
    runner=(qemu-aarch64-static -L /usr/aarch64-linux-gnu)
    link_flags=("-Wl,-z,common-page-size=65536")
fi
target=$here/../../tools/target-shell
nm -g --defined-only "$d/runtime.o" | awk 'NF==3 {print $3}' | sort > "$d/exports"
if nm -u "$d/runtime.o" | grep hirsel_core_; then exit 1; fi
ar rcs "$d/runtime.a" "$d/runtime.o"
for kind in network sim; do
    prefix=$d/$kind
    sim=0
    count=160
    if [[ $kind = sim ]]; then sim=1; count=213; fi
    awk -v sim="$sim" -v header="$prefix.header" -f "$here/slots.awk" "$target/shell.bzl" |
        sort > "$prefix.slots"
    test "$(wc -l < "$prefix.slots")" = "$count"
    awk -f "$here/signatures.awk" "$prefix.slots" "$d"/{core,kernel,capabilities}.hirsel
    awk '{print "hirsel_core_" $1}' "$prefix.slots" > "$prefix.names"
    sort -cu "$prefix.names"
    sort -cu "$d/exports"
    comm -23 "$prefix.names" "$d/exports" > "$prefix.missing"
    if test -s "$prefix.missing"; then cat "$prefix.missing"; exit 1; fi
    lib=$d/runtime.a
    {
        echo '.set HIRSEL_TASKS, 1'
        cat "$target/$arch-unknown-linux-gnu.s"
        echo '.section .data.rel.ro.hirsel_host_imports,"awR",%progbits'
        echo '.p2align 3'
        echo '__hirsel_atom_host_imports:'
        sed 's/^/.quad /' "$prefix.names"
        echo '.size __hirsel_atom_host_imports, . - __hirsel_atom_host_imports'
        echo '.section .hirsel_host_names,"R",%progbits'
        awk '{printf ".ascii \"%s%s\"\n", (NR>1 ? "\\0" : ""), $1}' "$prefix.names"
        echo '.section .hirsel_task_abi,"R",%progbits'
        awk '{print ".ascii \"" $0 "\\n\""}' "$prefix.header" "$prefix.slots"
    } | "$cc" -c -x assembler -o "$prefix.start.o" -
    "$cc" "${link_flags[@]}" -B"${LLD_DIR:-/usr/lib/llvm-21/bin}/" -fuse-ld=lld -pie -Wl,--build-id=none,-z,relro,-z,now,-z,noexecstack,--eh-frame-hdr \
        "-Wl,-T,$target/direct.ld,-Map,$prefix.map" "$prefix.start.o" "$lib" -pthread -o "$prefix.shell"
    readelf -WlSr "$prefix.shell" > "$prefix.elf"
    nm -g --defined-only "$prefix.shell" | awk '$2=="T" {print $3}' | sort > "$prefix.linked"
    sort -cu "$prefix.linked"
    grep -Fxq hirsel_core_secret_sign_key_from_seed "$prefix.linked"
    grep -Fxq hirsel_core_secret_agree "$prefix.linked"
    grep -Fxq hirsel_core_tls_accept_with_tickets "$prefix.linked"
    grep -Fxq hirsel_core_provide_process "$prefix.linked"
    grep -Fxq hirsel_core_provide_exec_op "$prefix.linked"
    grep -Fxq hirsel_core_places_within "$prefix.linked"
    grep -Fxq hirsel_core_mldsa65_verify "$prefix.linked"
    grep -Fxq hirsel_core_terminal_query "$prefix.linked"
    grep -Fxq hirsel_core_mlkem_io "$prefix.linked"
    readelf -Ws "$prefix.shell" | awk '$4 == "FUNC" && $5 == "GLOBAL" && $7 != "UND" && $8 == "hirsel_core_argon2id" { found = 1 } END { exit !found }'
    grep -Fxq hirsel_core_schedule_retire "$prefix.linked"
    grep -Fxq hirsel_core_scram_io "$prefix.linked"
    grep -Fxq hirsel_core_telemetry_io "$prefix.linked"
    grep -Fxq hirsel_core_resource_io "$prefix.linked"
    status=0
    "${runner[@]}" "$prefix.shell" || status=$?
    test "$status" = 103
    grep -Fq "$lib(runtime.o)" "$prefix.map"
    comm -12 "$prefix.names" "$prefix.linked" | cmp "$prefix.names" -
    if grep -F ".a(" "$prefix.map" | grep -Fv "$lib(runtime.o)"; then exit 1; fi
    if grep -Ei 'rust_eh_personality|__rust_|\.rcgu\.o|lib(std|rustc|hirsel_core_rt).*\.a\b|\.rlib\b' "$prefix.map"; then exit 1; fi
    echo "$kind $count slots"
done
