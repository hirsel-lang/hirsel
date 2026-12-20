#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
first=$1
second=$2
image=$first/hirsel-store-retain
target=$(cat "$first/target")
[[ $(cat "$second/target") == "$target" ]]
cmp "$image" "$second/hirsel-store-retain"
echo "$target byte-identical"
sha256sum "$image" "$second/hirsel-store-retain"
exec "$(dirname "$0")/linkage.sh" "$first"
