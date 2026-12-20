#!/bin/bash
set -euo pipefail

cd "$(dirname "$(readlink -f "$0")")/.."
export PYTHONDONTWRITEBYTECODE=1
driver=$(realpath -- "${HIRSEL_BIN:-$(command -v hirsel)}")
runtime=$(dirname "$driver")/toolchain/shell
[[ -x $driver && -s $runtime ]] || { echo "set HIRSEL_BIN to a native Hirsel kit" >&2; exit 1; }

results="${HIRSEL_BRIEFS:-$HOME/.local/share/hirsel/evidence}/rtc10/nightly"
mkdir -p "$results"
run=$(mktemp -d "$results/$(date -u +%Y-%m-%dT%H%M%SZ)-XXXXXX")
trap 'rm -rf -- "$run/bundle" "$run/store" "$run/frames.hirsel" "$run/inputs.json" "$run/realtime"' EXIT

# N3 lives in the realtime commit core/programs/realtime_cohort pins; it builds against this checkout.
checkout=$(python3 -c 'import sys; sys.path.insert(0, "core/tools"); from pathlib import Path
from pinned_workspace import realtime; print(realtime(Path(sys.argv[1]), Path(sys.argv[2])))' "$run" "$driver")
runner=$checkout/webrtc_sfu/nightly/run.py
python3 "$runner" build --compiler "$driver" --runtime "$runtime" --scratch "$run"
python3 "$runner" run --scratch "$run"
