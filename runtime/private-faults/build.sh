#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
here=$(dirname "$(realpath "$0")")
direct=$here/../hirsel-direct-shells
builder=$(realpath "${1:?rt-build executable}")
target=${3:?linux-x86_64, linux-arm64 or darwin-arm64}
profiles=(disk)
case $target in
    linux-x86_64) arch=x86_64; profiles+=(w2) ;;
    linux-arm64) arch=aarch64 ;;
    darwin-arm64) compiler=$(realpath "${4:?hirsel-compiler executable}") ;;
    *) exit 2 ;;
esac
mkdir -p "${2:?output directory}/private-faults/$target"
out=$(realpath "$2/private-faults/$target")
work=$(mktemp -d "$out/.build.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
cd "$work"
bash "$direct/components.sh" "$work" --assemble "$target"
compile() {
    "$builder" --runtime-build --emit=obj --target="$target" < "$1.hirsel" > "$1.o"
}
for unit in core platform; do compile "$unit"; done
# Keep the pinned imports and replace their definitions only in the private units.
sed -Ei 's/^pub fn hirsel_core_(hostfile_drop|os_run_with_sources)\(/fn standard_\1(/' kernel.hirsel
cat "$here/kernel.hirsel" >>kernel.hirsel
mv kernel.hirsel kernel.base
mv capabilities.hirsel base
for profile in "${profiles[@]}"; do
    names='os_run|host_op|host_dir_entry|host_at|host_stat|host_io'
    objects=()
    if [[ $profile == w2 ]]; then
        names+='|host_clock'
        sed -E 's/^pub fn hirsel_core_(host_sleep_until|host_sleep_until_wall|host_wait_until)\(/fn standard_\1(/' kernel.base >kernel.hirsel
        cat "$here/w2-clock.inc" >>kernel.hirsel
        (cd "$here/../hirsel-crash-model" && "$builder" --runtime-build --emit=obj native host) >model.o
        objects+=(model.o)
    else
        cp kernel.base kernel.hirsel
    fi
    compile kernel
    sed -E "s/^pub fn hirsel_core_($names)\\(/fn standard_\\1(/" base >capabilities.hirsel
    cat "$here/common.hirsel" "$here/$profile/"*.hirsel >>capabilities.hirsel
    if [[ $profile == disk ]]; then cat "$here/${target%%-*}.inc" >>capabilities.hirsel; fi
    compile capabilities
    if [[ $target == darwin-arm64 ]]; then
        awk -v sim=1 -v header=sim.header -f "$direct/slots.awk" "$direct/../../tools/target-shell/shell.bzl" | sort >sim.slots
        awk -f "$direct/signatures.awk" sim.slots core.hirsel kernel.hirsel capabilities.hirsel
        sed 's/linux-lp64/darwin-lp64/' sim.header sim.slots >sim.abi
        {
            sha256sum sim.abi | cut -d' ' -f1 | xxd -r -p
            awk '{print "hirsel_core_" $1}' sim.slots | tr '\n' '\0'
        } | "$compiler" darwin-shell >sim.shell
        llvm-ar --format=darwin rcsD runtime.a sim.shell kernel.o platform.o capabilities.o core.o
        llvm-nm -u runtime.a >imports
        if grep -E '[[:space:]]_(fsync|fdatasync)$' imports; then exit 1; fi
    else
        ld.lld -r kernel.o platform.o capabilities.o core.o "${objects[@]}" -o runtime.o
        bash "$direct/link.sh" "$work" "$arch"
    fi
    llvm-nm -g --defined-only runtime.a >symbols
    grep -q " hirsel_core_fault_$profile$\| _hirsel_core_fault_$profile$" symbols
    if [[ $target == darwin-arm64 ]]; then
        mv sim.shell "$out/sim.shell"
        sha256sum "$out/sim.shell" | cut -d' ' -f1 >"$out/sim.descriptor"
        mv runtime.a "$out/libhirsel_direct_sim_v1.a"
    else
        mv sim.shell "$out/$profile.shell"
        mv runtime.a "$out/$profile.a"
    fi
done
if [[ $target == darwin-arm64 ]]; then
    printf 'HIRSEL_DISK_FAULT_RUNTIME=%q\nHIRSEL_DISK_FAULT_ARCHIVE=%q\n' "$out/sim.shell" "$out/libhirsel_direct_sim_v1.a"
else
    printf 'HIRSEL_DISK_FAULT_RUNTIME=%q\nHIRSEL_DISK_FAULT_ARCHIVE=%q\n' "$out/disk.shell" "$out/disk.a"
fi
if [[ $target == linux-x86_64 ]]; then printf 'HIRSEL_STORE_CRASH_RUNTIME=%q\n' "$out/w2.shell"; fi
