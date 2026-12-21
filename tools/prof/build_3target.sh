#!/usr/bin/env bash
# Build the checked reader with the prepared compiler and the supervisor
# with the same bare compiler used for the kit's three runtime archives.
set -euo pipefail
export LC_ALL=C
kit=$(realpath "${1:?extracted native Linux x86-64 kit}")
builder=$(realpath "${2:?matching hirsel-runtime-build}")
lib=$(realpath "${3:?runtime archives}")
# Without the Darwin libSystem text stub only Linux x86-64 is built.
sdk=${4:-}
out=$(realpath -m "${5:?kit staging root}")
cd "$(dirname "$0")/../.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
bash tools/prof/cross/compile.sh "$kit" "$work"
launcher=runtime/hirsel-launcher-shell
targets=(linux-x86_64)
if [[ -n $sdk ]]; then
    sdk=$(realpath "$sdk")
    targets+=(linux-arm64 darwin-arm64)
fi
for target in "${targets[@]}"; do
    dest=$out/$target/libexec/hirsel
    mkdir -p "$dest"
    "$work/compiler/emit" "$target" <"$work/package" >"$work/reader.o"
    archive="$lib/libhirsel_rt_${target//-/_}.a"
    rt=("$builder" --runtime-build --target="$target" --emit=obj)
    if [[ $target == darwin-arm64 ]]; then
        "${rt[@]}" "$launcher/native" "$launcher/darwin" "$launcher/archive.hirsel" runtime/kit/prepared_arm64/{host,darwin}.hirsel >"$work/host.o"
        "${rt[@]}" tools/prof/darwin.hirsel >"$work/supervisor.o"
        ld64.lld-21 -arch arm64 -platform_version macos 26 26 -no_fixup_chains -e _hirsel_core_prof_main \
            "$work/supervisor.o" "$work/reader.o" "$work/host.o" "$archive" "$sdk" -o "$dest/prof"
    else
        "${rt[@]}" tools/prof/native tools/prof/linked.hirsel >"$work/supervisor.o"
        # Keep the supervisor's private perf ring implementation local.
        llvm-objcopy-21 --keep-global-symbol=hirsel_core_prof_main "$work/supervisor.o"
        if [[ $target == linux-arm64 ]]; then
            "${rt[@]}" "$launcher/native" "$launcher/linux" "$launcher/archive.hirsel" "$launcher/arm64.hirsel" \
                tools/self-hosting/prepared_host{,_linux,_arm64,_linux_arm64}.hirsel runtime/kit/prepared_arm64/{host,linux}.hirsel >"$work/host.o"
            sed -n '/^.globl hirsel_sigreturn/,/^.macro slot/{/^.macro slot/!p;}' \
                runtime/kit/prepared_entry_arm64_linux.s | aarch64-linux-gnu-as -o "$work/sys.o"
            cc=(aarch64-linux-gnu-gcc -Wl,-Ttext-segment=0x800000 "$work/host.o" "$work/sys.o")
        else
            llvm-objcopy-21 --redefine-sym main=hirsel_core_prof_entry "$work/reader.o"
            cc=(gcc)
        fi
        "${cc[@]}" -static -no-pie -Wl,--defsym,main=hirsel_core_prof_main,-z,noexecstack \
            "$work/supervisor.o" "$work/reader.o" "$archive" -o "$dest/prof"
    fi
    chmod 500 "$dest/prof"
done
