#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
work=${1:?expected a fresh workspace}
pack=$work/pack-ops
arch=${SDK_ARCH:-x86_64}
target=linux-$arch
case $arch in
    x86_64) triple=x86_64-unknown-linux-gnu; copy=objcopy ;;
    arm64) triple=aarch64-unknown-linux-gnu; copy=aarch64-linux-gnu-objcopy ;;
    darwin-arm64) triple=aarch64-apple-darwin; target=$arch ;;
    *) exit 64 ;;
esac
launcher=runtime/hirsel-launcher-shell
mkdir "$pack"
cp tools/sdk-dist/{pack,native}.hirsel "$pack/"
manifest() {
    sed "s/@HASH@/$1/; s/x86_64-unknown-linux-gnu/$triple/" tools/sdk-dist/host.hcfg.in > "$pack/hirsel.hcfg"
}
{
    cat "$launcher/native/abi.hirsel" "$launcher/local.hirsel" tools/sdk-dist/host/{current,files,probe}.hirsel
    if [[ $target == darwin-arm64 ]]; then
        sed -n '/^extern fn \(fsync\|proc_pidpath\)(/d; /^extern fn /p
            /^fn status(/,/^fn sync_close(/p; /^fn rename_file(/,/^fn image_path(/p
            /^fn fd_path(/,/^}/p' "$launcher/darwin/files.hirsel" |
            sed '/^fn \(image_path\|sync_close\)(/d; /^fn status(/i@private_kernel'
        sed -n '/^fn held(/,/^}/p' "$launcher/native/files.hirsel" | sed '/^fn /i@private_kernel'
        sed -n '/^extern fn /p; /^fn process_event(/,/^}/p' "$launcher/darwin/watch.hirsel" | sed '/^fn /i@private_kernel'
        sed -n '/^extern fn mkstemp(/d; /^const /p; /^extern fn /p; /^fn temporary(/,/^fn snapshot(/p
            /^    let size = count(image)/,/^}/p' "$launcher/darwin/process.hirsel" | sed '/^fn temporary(/i@private_kernel'
        cat tools/sdk-dist/host/{darwin,darwin_probe}.hirsel
    else
        cat "$launcher/linux/files.hirsel"
        awk '/^fn (mount_id|launcher_open)\(/ && !started { print "@private_kernel"; started=1 } started' "$launcher/$arch.hirsel"
        sed -n '/^const str_run:/p; /^fn memory_file(/,/^}/p; /^fn sealed(/,/^}/p' "$launcher/linux/process.hirsel" |
            sed '/^fn /i@private_kernel'
        cat tools/sdk-dist/host/{linux,linux_probe}.hirsel
    fi
} | "$RT_BUILD" --runtime-build --emit=obj --target="$target" > "$work/launcher.o"
"${LLVM_NM:-llvm-nm-21}" -gj --defined-only "$work/launcher.o" | sed -nE 's/^_?(hirsel_core_sdk_.*)$/\1/p' | sort > "$work/exports"
if [[ $target == darwin-arm64 ]]; then
    cp "$work/launcher.o" "$work/host.o"
else
    test -z "$(nm -u "$work/launcher.o")"
    "$copy" --keep-global-symbols="$work/exports" "$work/launcher.o" "$work/host.o"
fi
"${LLVM_AR:-llvm-ar-21}" rcsD "$pack/host.a" "$work/host.o"
manifest "$(sha256sum "$pack/host.a" | cut -d' ' -f1)"
(cd "$work" && "${HIRSEL:-hirsel}" lock . --offline)
"${HIRSEL:-hirsel}" inspect "$pack" --foreign-header local/pack_ops@0/native > "$work/native.h"
sed -n 's/^.*section(HIRSEL_ABI_SECTION))) = "\(.*\)";$/\1/p' "$work/native.h" |
    while IFS= read -r lines; do printf '%b' "$lines"; done > "$work/abi"
cut -d' ' -f1 "$work/abi" | sort | cmp - "$work/exports"
if [[ $target == darwin-arm64 ]]; then
    llvm-objcopy-21 --add-section "__TEXT,__hirsel_abi=$work/abi" "$work/host.o" "$work/sdk.o"
else
    "$copy" --add-section ".hirsel_abi=$work/abi" --set-section-flags .hirsel_abi=readonly "$work/host.o" "$work/sdk.o"
fi
"${LLVM_AR:-llvm-ar-21}" rcsD "$pack/product.a" "$work/sdk.o"
mv "$pack/product.a" "$pack/host.a"
manifest "$(sha256sum "$pack/host.a" | cut -d' ' -f1)"
