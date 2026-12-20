#!/usr/bin/env bash
set -euo pipefail
builder=$(realpath "${1:?pass hirsel-runtime-build}")
target=${2:?pass linux-x86_64, linux-arm64 or darwin-arm64}
mkdir -p "${3:?pass output directory}"
out=$(realpath "$3")
cd "$(dirname "$0")"
case "$target" in
    linux-x86_64) cc=gcc; linker=ld; inputs=(native linux x86_64.hirsel) ;;
    linux-arm64) cc=aarch64-linux-gnu-gcc; linker=aarch64-linux-gnu-ld; inputs=(native linux arm64.hirsel) ;;
    darwin-arm64) inputs=(native darwin) ;;
    *) echo "unsupported launcher target $target" >&2; exit 64 ;;
esac
if [[ $# == 4 && $target == linux-x86_64 ]]; then
    inputs+=(archive.hirsel)
else
    test $# == 3
    inputs+=(local.hirsel)
fi
"$builder" --runtime-build --target="$target" --emit=obj "${inputs[@]}" >"$out/$target.o"
if [[ $target == darwin-arm64 ]]; then
    clang -target arm64-apple-macos26 -c entry.S -o "$out/$target.entry.o"
    # Cross-link for Mach-O inspection on Linux. SDK imports remain unbound.
    "${LD64:-ld64.lld-21}" -arch arm64 -platform_version macos 26 26 -no_fixup_chains \
        -undefined dynamic_lookup -e __start -o "$out/$target" "$out/$target.entry.o" "$out/$target.o"
elif [[ $# == 4 ]]; then
    gcc -c -DHIRSEL_ARCHIVE entry.S -o "$out/$target.entry.o"
    gcc -static -no-pie -Wl,--build-id=none,-T,headers.ld,-Map,"$out/$target.map" \
        "$out/$target.entry.o" "$out/$target.o" "$4" -o "$out/$target"
else
    "$cc" -c entry.S -o "$out/$target.entry.o"
    "$linker" -static -o "$out/$target" "$out/$target.entry.o" "$out/$target.o"
fi
if [[ $target == linux-* ]]; then
    llvm-nm -u "$out/$target" >"$out/$target.undefined"
    test ! -s "$out/$target.undefined"
fi
