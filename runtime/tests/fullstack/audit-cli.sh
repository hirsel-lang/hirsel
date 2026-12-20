#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
here=$(dirname "$(realpath "$0")")
. "$here/audit-common.sh"
exe=$(realpath "${1:?pass the staged x86-64 CLI}")
dir=${2:?pass a fresh audit directory}
mkdir "$dir"
tools=$(dirname "$exe")/toolchain
audit_file "$exe" stripped "$dir/hirsel"
audit_file "$tools/launcher-shell" static "$dir/launcher-shell"
audit_file "$tools/tasks-shell" dynamic "$dir/tasks-shell"
for image in "$tools/launcher-shell" "$exe"; do
    audit_slots "$image" "$dir/launcher-shell.nm" 0x400000 "$dir/${image##*/}"
done
