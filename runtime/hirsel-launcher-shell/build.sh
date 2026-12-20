#!/usr/bin/env bash
set -euo pipefail
builder=$(realpath "${1:?pass hirsel-runtime-build}")
target=${2:?pass linux-x86_64, linux-arm64 or darwin-arm64}
mkdir -p "${3:?pass output directory}"
out=$(realpath "$3")
cd "$(dirname "$0")/../.."
shell=runtime/hirsel-launcher-shell
transport=tools/self-hosting
host="$transport/prepared_host"
net=("${host}_net.hirsel" "${host}_net_${target%-*}.hirsel")
if [[ $target == *-arm64 ]]; then net+=("${host}_clock.hirsel"); fi
case "$target" in
    linux-x86_64) cc=gcc; inputs=("$shell/native" "$shell/linux" "$shell/x86_64.hirsel") ;;
    linux-arm64) cc=aarch64-linux-gnu-gcc; inputs=("$shell/native" "$shell/linux" "$shell/arm64.hirsel" "${host}_linux_arm64.hirsel") ;;
    darwin-arm64) inputs=("$shell/native" "$shell/darwin" "${host}_darwin_shell.hirsel") ;;
    *) echo "unsupported launcher target $target" >&2; exit 64 ;;
esac
inputs+=("$host.hirsel" "${host}_${target%-*}.hirsel" "${host}_${target#*-}.hirsel")
inputs+=("$shell/archive.hirsel")
if [[ $# == 4 ]]; then
    runtime=$(realpath "$4")
else
    test $# == 3
    # Standalone shells use the same scheduled runtime as the prepared kits.
    runtime="$out/$target.runtime.a"
    (
        cd runtime
        os=${target%-*}
        arch=${target#*-}
        if [[ $os == darwin ]]; then
            platform=(hirsel-rt-host-darwin/native/*.hirsel hirsel-rt-reactor/native/{shared,socket}.hirsel
                hirsel-rt-reactor/darwin/*.hirsel hirsel-exec-helper/{requests,wire}.hirsel
                hirsel-exec-helper/darwin/*.hirsel hirsel-rt-contained/darwin/*.hirsel
                hirsel-prof-native/{observation.hirsel,darwin/*.hirsel} hirsel-rt-kernel/platform/darwin_desktop.hirsel)
        else
            platform=(hirsel-rt-host/native/*.hirsel hirsel-rt-reactor/native/*.hirsel
                hirsel-rt-contained/bare/*.hirsel hirsel-exec-helper/*.hirsel hirsel-prof-native/*.hirsel)
        fi
        "$builder" --runtime-build --target="$target" --emit=archive "${platform[@]}" \
            hirsel-rt-kernel/{bare,scheduled,host}/*.hirsel hirsel-rt-kernel/observed/charge.hirsel \
            hirsel-rt-tls/{reactor.hirsel,bare/*.hirsel,native/*.hirsel,pq/keccak.hirsel,mldsa/*.hirsel} \
            hirsel-rt-kernel/platform/{"$arch","$os"}.hirsel hirsel-core-rt/platform/"$os".hirsel \
            hirsel-rt-sim/bare/*.hirsel hirsel-core-rt/bare/*.hirsel >"$runtime"
    )
fi
"$builder" --runtime-build --target="$target" --emit=obj "${inputs[@]}" >"$out/$target.o"
"$builder" --runtime-build --target="$target" --emit=obj "${net[@]}" >"$out/$target.host.o"
"$transport/prepared-hybrid.sh" "$target" "$builder" >"$out/$target.hybrid.o"
cd "$shell"
objects=("$out/$target.entry.o" "$out/$target.o" "$out/$target.host.o" "$out/$target.hybrid.o" "$runtime")
if [[ $target == darwin-arm64 ]]; then
    clang-21 -target arm64-apple-macos26 -c entry.S -o "$out/$target.entry.o"
    "${LD64:-ld64.lld-21}" -arch arm64 -platform_version macos 26 26 -no_fixup_chains \
        -undefined dynamic_lookup -e __start -o "$out/$target" "${objects[@]}"
else
    flags=()
    if [[ $target == linux-x86_64 ]]; then
        flags=(-DHIRSEL_ARCHIVE -Wl,--build-id=none,-T,headers.ld,-Map,"$out/$target.map")
    else
        flags=(-DHIRSEL_ARM64_MAIN)
    fi
    "$cc" -static -no-pie "${flags[@]}" -c entry.S -o "$out/$target.entry.o"
    "$cc" -static -no-pie "${flags[@]}" "${objects[@]}" -o "$out/$target"
    llvm-nm -u "$out/$target" >"$out/$target.undefined"
    test ! -s "$out/$target.undefined"
fi
