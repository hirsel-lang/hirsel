#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
export kits out build qemu
kits=$(realpath "${1:?pass the kits directory}")
out=$(realpath -m "${2:?pass a fresh output directory}")
build=$(realpath "${3:?pass the directory with rt-build and runtime archives}")
qemu=$(realpath "${4:?pass static qemu-aarch64}")
mkdir -m700 "$out"
cd "$(dirname "$(realpath "$0")")"
. ./config.sh
status=0
stage() {
    local name=$1
    shift
    echo "== $name =="
    if "$@" 2>&1 | tee "$out/$name.log"; then
        echo "PASS $name" | tee -a "$out/results"
    else
        local code=$?
        echo "FAIL $name ($code)" | tee -a "$out/results"
        status=1
    fi
}
stage sources bash prepare.sh
test "$status" = 0 || exit 1
mkdir "$out/x86_64" "$out/arm64"
stage supervision bash exec.sh
stage consumer bash guest.sh
stage admission bash admission.sh
stage direct bash network.sh
stage cross bash cross.sh
stage recovery bash recovery.sh
stage audit bash audit.sh
stage installed bash installed.sh
cat "$out/results"
exit "$status"
