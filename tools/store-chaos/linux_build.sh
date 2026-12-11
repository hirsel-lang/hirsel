#!/usr/bin/env bash
# Package the private runtime and the native Linux fixture copied to the guest.
set -euo pipefail

output=$1
host=$(uname -m)
arch=${2:-$host}
driver=//:hirsel-cli-bin-hirsel
runtime="//:core-disk-fault-runtime-archives[$arch]"
production="//:hirsel-core-rt-archives[$host]"
kit=//tools/buck2/native-toolchain:kit
store_tool='//:toolchain-helpers[store_tool]'
outputs=$(.buck2/bin/buck2 build -j4 --show-json-output "$driver" "$runtime" "$production" "$kit" "$store_tool")
path_for() { jq -er --arg target "root$1" '.[$target]' <<< "$outputs"; }
compiler=$(path_for "$driver")
archive=$(path_for "$runtime")
link_kit=$(path_for "$kit")
prefix="$output/toolchain"
verifier="$output/verifier"
mkdir -p "$output"
"$compiler" core-product --install "$prefix" --runtime "$archive" \
  --target "$arch-unknown-linux-gnu" --link-kit "$link_kit"
python3 tools/store-chaos/build.py "$prefix/hirsel" "$output/fixture" \
  --target "$arch-unknown-linux-gnu"

# HIRSEL_CHAOS_DRIVER uses a production runtime and the ordinary Store helper.
"$compiler" core-product --install "$verifier" --runtime "$(path_for "$production")" \
  --target "$host-unknown-linux-gnu" --link-kit "$link_kit"
install -D "$(path_for "$store_tool")/store_tool" "$verifier/libexec/hirsel/store_tool"
cp tools/store-chaos/{fault_disk,linux_guest,linux_devices,log_writes,ring}.py "$output/"
