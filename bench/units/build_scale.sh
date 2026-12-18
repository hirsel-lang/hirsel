#!/usr/bin/env bash
# Build the session server on units and its helpers in a private measurement directory.
# Usage: taskset -c 8-11 build_scale.sh --rust-control ROOT SCRATCH DRIVER RUNTIME [SIDE [hardware|software|toolsrv|loadgen|hirsel]]
# session_u lands in SCRATCH/bin (scale.py's untied sides) and in SCRATCH/SIDE
# (default `lang`).
set -euo pipefail

if [[ ${1:-} != --rust-control || -z ${2:-} ]]; then
    echo "expected --rust-control ROOT" >&2
    exit 2
fi
control=$(realpath "$2")
shift 2
stage=${5:-all}
if [[ $stage == all ]]; then
    for step in hardware software toolsrv loadgen hirsel; do
        "$0" --rust-control "$control" "$1" "$2" "$3" "${4:-lang}" "$step"
    done
    exit
fi
if [[ ${UNITS_BUILD_UNDER_CAP:-0} != 1 ]]; then
    root=$(cd "$(dirname "$0")/../.." && pwd)
    export HIRSEL_JOBS=4 UNITS_BUILD_UNDER_CAP=1
    exec "$root/tools/capped" "$0" --rust-control "$control" "$@"
fi

scratch=$(realpath -m "$1")
if [[ $stage == hirsel ]]; then
    driver=$(realpath "$2")
    runtime=$(realpath "$3")
fi
side=${4:-lang}
cd "$(dirname "$0")/../.."
case "$(taskset -pc $$ | awk '{print $NF}')" in
    8-11|8,9,10,11) ;;
    *) echo "pin the builder with taskset -c 8-11" >&2; exit 1 ;;
esac
cargo_target=${UNITS_CARGO_TARGET:-$scratch/build/cargo}
if [[ $stage == hardware || $stage == software ]]; then
    python3 bench/units/rust/control.py --rust-control "$control" "$cargo_target" "$stage"
fi
mkdir -p "$scratch"/{bin,build,store,software,"$side"}
case "$stage" in
    hardware)
        cp "$cargo_target/release/twin" "$scratch/bin/"
        ;;
    software)
        cp "$cargo_target/release/twin" "$scratch/software/"
        ;;
    toolsrv)
        python3 bench/units/build.py --toolsrv "$scratch/bin/toolsrv" "$control"
        ;;
    loadgen)
        python3 bench/units/build.py --loadgen "$scratch/bin/loadgen" "$control" "$scratch/build/loadgen"
        for variant in drain detail churn; do
            ln -sf loadgen "$scratch/bin/loadgen_$variant"
        done
        ;;
    hirsel)
        # The partitions' log directory is the program's directory grant.
        UNITS_DIR="$scratch/store" UNITS_LIMIT=1073741824 \
            python3 bench/units/build.py bench/units/session_u.hirsel "$scratch/build/live" "$driver" "$runtime"
        cp "$scratch/build/live/session_u" "$scratch/bin/"
        cp "$scratch/build/live/session_u" "$scratch/$side/"
        ;;
    *) echo "unknown session build stage $stage" >&2; exit 2 ;;
esac
