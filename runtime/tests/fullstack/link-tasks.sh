#!/usr/bin/env bash
# Add the runtime's existing cooperative yield operation to the Sim interface.
set -euo pipefail
export LC_ALL=C
here=$(dirname "$(realpath "$0")")
out=$(realpath -m "${2:?pass a fresh output directory}")
mkdir "$out"
cd "${1:?pass the prepared Sim178 directory}"
arch=${3:-x86_64}
case "$arch" in
    x86_64) page=4096; cc=cc; objcopy=objcopy; archive=50aa8de7f86951ee4dd53a9cf304bb2df39ea9f7a9c0c7cdf60ff977e5b6a82b ;;
    aarch64) page=65536; cc=aarch64-linux-gnu-gcc; objcopy=aarch64-linux-gnu-objcopy; archive=4499503e4256e65906d0829e805e46889fb6a96c6acc8bb7ea33b62e3299befd ;;
    *) exit 64 ;;
esac
echo "$archive  libhirsel_direct_sim_v1.a" | sha256sum -c -
sha256sum -c - <<'PINS'
876102c3a787ef76d54e287b523041fd8cdd7cb118c2eff895a9daee863d7443  sim.slots
0649baeeb62d0ebd6ae78d95223ef1aa3c4694f9d0ff026458c79e5b1a089318  sim.header
381672c4408f338823f6b702c77efc4f4e47cc0c39c296bae68f23b5fbf6cf23  sim.ld
PINS
{ cat sim.slots; echo 'direct_yield bool(ctx)'; } | sort > "$out/slots"
awk '{print "hirsel_core_" $1}' "$out/slots" > "$out/names"
sort -cu "$out/names"
{
    echo '.set HIRSEL_TASKS, 1'
    cat "$here/../../../tools/target-shell/$arch-unknown-linux-gnu.s"
    echo '.section .data.rel.ro.hirsel_host_imports,"awR",%progbits'
    echo '.p2align 3'
    echo '__hirsel_atom_host_imports:'
    sed 's/^/.quad /' "$out/names"
    echo '.size __hirsel_atom_host_imports, . - __hirsel_atom_host_imports'
    echo '.section .hirsel_host_names,"R",%progbits'
    awk '{printf ".ascii \"%s%s\"\n", (NR>1 ? "\\0" : ""), $1}' "$out/names"
    echo '.section .hirsel_task_abi,"R",%progbits'
    awk '{print ".ascii \"" $0 "\\n\""}' sim.header "$out/slots"
} | "$cc" -c -x assembler -o "$out/start.o" -
"$cc" -B"${LLD_DIR:-/usr/lib/llvm-21/bin}/" -fuse-ld=lld -pie \
    -Wl,-z,common-page-size="$page",--build-id=none,-z,relro,-z,now,-z,noexecstack,--eh-frame-hdr,-T,sim.ld,-Map,"$out/link.map" \
    "$out/start.o" libhirsel_direct_sim_v1.a -pthread -o "$out/tasks-shell"
"$objcopy" --dump-section .hirsel_host_names="$out/host" --dump-section .hirsel_task_abi="$out/abi" "$out/tasks-shell" "$out/check"
{ cat "$out/host"; printf '\0'; cat "$out/abi"; } | sha256sum
sha256sum "$out/tasks-shell"
