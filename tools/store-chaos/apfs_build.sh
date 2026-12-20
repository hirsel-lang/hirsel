#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/../.."
source tools/store-chaos/linux_build.sh
output=$1
compiler=$(realpath -- "${HIRSEL_BIN:-$(command -v hirsel)}")
runtime=${HIRSEL_DISK_FAULT_RUNTIME:?supply the Darwin Direct shell with the disk fault provider}
archive=${HIRSEL_DISK_FAULT_ARCHIVE:?supply the Darwin runtime archive for the durability check}
[[ -s $archive ]] || { echo "missing Darwin archive: $archive" >&2; exit 1; }

# Check every member, including those the fixture link does not reach.
symbols=$(mktemp)
trap 'rm -f -- "$symbols" "$symbols.err"' EXIT
"${LLVM_NM:-llvm-nm}" --undefined-only --print-file-name --no-sort "$archive" >"$symbols" 2>"$symbols.err" || {
  cat "$symbols.err" >&2
  exit 1
}
if grep -Ev '^$|: no symbols$' "$symbols.err" >&2; then
  exit 1
fi
if grep -E '[[:space:]]_(fsync|fdatasync)$' "$symbols" >&2; then
  echo 'Darwin durability requires fcntl(F_FULLFSYNC)' >&2
  exit 1
fi
build_disk_fixture "$output" aarch64-apple-darwin "$compiler" "$runtime"
file "$output/fixture"
