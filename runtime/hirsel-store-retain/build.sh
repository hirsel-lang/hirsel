#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
here=$(dirname "$(realpath "$0")")
kit=$(realpath -e "${1:?pass the prepared host kit}")
project=$(realpath -e "${2:?pass a staged workspace}")
target=${3:?pass a desktop target}
out=$(realpath -m "${4:?pass a fresh output directory}")
shell=$(realpath -e "${5:-$kit/toolchain/tasks-shell}")
case $target in
    linux-x86_64) triple=x86_64-unknown-linux-gnu; store=/proc/self/fd/8/. ;;
    linux-arm64) triple=aarch64-unknown-linux-gnu; store=/proc/self/fd/8/. ;;
    darwin-arm64) triple=aarch64-apple-darwin; store=/dev/fd/8 ;;
    *) exit 64 ;;
esac
mkdir "$out"
cd "$project"
dirs=(--dir "$store")
if [[ -f prepared-root ]]; then dirs+=(--grant "ReadOnlyDir=$(<prepared-root)"); fi
"$kit/hirsel" lock . --offline
"$kit/hirsel" build retain --frozen --target "$triple" --runtime "$shell" \
    --package-store "$here/../../core/vendor" "${dirs[@]}" --grant Clock --grant Random \
    --grant Tasks --grant Stdin --grant Stderr --grant Stdout --grant Args -o hirsel-store-retain
mv hirsel-store-retain "$out/"
printf '%s\n' "$target" >"$out/target"
