#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
t=$(cd "$(dirname "$0")" && pwd -P)
target=${1:?darwin-arm64}
[[ $target == darwin-arm64 ]] || exit 64
out=$(realpath "${2:?staged directory containing hirsel.o}")
builder=$(realpath "${3:?hirsel-runtime-build}")
lib=$(realpath "${4:?runtime archive directory}")/libhirsel_rt_${target//-/_}.a
stub=$(realpath "${5:?libSystem.tbd}")
root=$(cd "$t/../.." && pwd -P)
cd "$root"
t=tools/self-hosting
kit=runtime/kit
shell=runtime/hirsel-launcher-shell
inputs=("$shell/darwin" "$kit/prepared_arm64/darwin.hirsel" "$t"/prepared_host{,_darwin,_arm64}.hirsel)
host=("$t"/prepared_host_{net,net_darwin,clock}.hirsel runtime/hirsel-direct-shells/darwin/trust.hirsel)
"$builder" --runtime-build --target="$target" --emit=obj "${host[@]}" >"$out/host.o"
"$builder" --runtime-build --target="$target" --emit=obj runtime/hirsel-rt-tls/pq "$t/prepared_hybrid.hirsel" >"$out/hybrid.o"
"$builder" --runtime-build --target="$target" --emit=obj "$shell/native" "${inputs[@]}" "$shell/archive.hirsel" "$kit/prepared_arm64/host.hirsel" >"$out/platform.o"
# The builder reads only paths beneath its working directory.
(cd / && "$builder" --runtime-link --target=darwin-arm64 --emit=launcher "${stub#/}" --system-trust \
    "${out#/}"/{hirsel,platform,host,hybrid}.o "${lib#/}") >"$out/hirsel"
chmod 500 "$out/hirsel"
