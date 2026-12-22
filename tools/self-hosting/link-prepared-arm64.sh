#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
t=$(cd "$(dirname "$0")" && pwd -P)
target=${1:?linux-arm64 or darwin-arm64}
out=$(realpath "${2:?staged directory containing hirsel.o}")
builder=$(realpath "${3:?hirsel-runtime-build}")
lib=$(realpath "${4:?runtime archive directory}")/libhirsel_rt_${target//-/_}.a
if [[ "$target" == darwin-arm64 ]]; then stub=$(realpath "${5:?libSystem.tbd}"); fi
root=$(cd "$t/../.." && pwd -P)
cd "$root"
t=tools/self-hosting
kit=runtime/kit
shell=runtime/hirsel-launcher-shell
case "$target" in
    linux-arm64)
        inputs=("$shell/linux" "$shell/arm64.hirsel" "$kit/prepared_arm64/linux.hirsel" "$t/prepared_host_linux_arm64.hirsel")
        ;;
    darwin-arm64)
        inputs=("$shell/darwin" "$kit/prepared_arm64/darwin.hirsel")
        ;;
    *) exit 64 ;;
esac
inputs+=("$t/prepared_host.hirsel" "$t/prepared_host_${target%-*}.hirsel" "$t/prepared_host_arm64.hirsel")
host=("$t/prepared_host_net.hirsel" "$t/prepared_host_net_${target%-*}.hirsel" "$t/prepared_host_clock.hirsel")
if [[ "$target" == linux-arm64 ]]; then
    host+=(runtime/hirsel-serving-linux/{abi,activation,child,delegation,compiler_service,compiler_launch}.hirsel)
fi
"$builder" --runtime-build --target="$target" --emit=obj "${host[@]}" >"$out/host.o"
"$builder" --runtime-build --target="$target" --emit=obj runtime/hirsel-rt-tls/pq "$t/prepared_hybrid.hirsel" >"$out/hybrid.o"
"$builder" --runtime-build --target="$target" --emit=obj "$shell/native" "${inputs[@]}" "$shell/archive.hirsel" "$kit/prepared_arm64/host.hirsel" >"$out/platform.o"
if [[ "$target" == darwin-arm64 ]]; then
    # The builder reads only paths beneath its working directory.
    (cd / && "$builder" --runtime-link --target=darwin-arm64 --emit=launcher "${stub#/}" \
        "${out#/}"/{hirsel,platform,host,hybrid}.o "${lib#/}") >"$out/hirsel"
else
    aarch64-linux-gnu-as -I "$kit" "$kit/prepared_entry_arm64_linux.s" -o "$out/entry.o"
    aarch64-linux-gnu-gcc -static -pthread -no-pie -Wl,-Ttext-segment=0x800000,-z,noexecstack,-Map,"$out/hirsel.map" \
        -o "$out/hirsel" "$out"/{entry,hirsel,platform,host,hybrid}.o "$lib"
fi
chmod 500 "$out/hirsel"
