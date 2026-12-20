#!/usr/bin/env bash
# Cross-link every member without Xcode, using the same library lists as the kit.
set -euo pipefail
export LC_ALL=C
shipping=$(realpath "${1:?pass embed output directory}")
gate=$(realpath "${2:?pass embed-gate output directory}")
cd "$(dirname "$0")/../.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
ld=${LD64_LLD:-ld64.lld}
if ! command -v "$ld" >/dev/null && [[ -z ${LD64_LLD:-} ]]; then ld=ld64.lld-21; fi

python3 -B - "$work" <<'PY'
import json
from pathlib import Path
import sys

sys.path.insert(0, "tools/buck2/native-toolchain")
from link_kit import IOS_RUNTIME_EXPORTS, darwin_library, symbol_names

root = Path("tools/native-toolchain")
work = Path(sys.argv[1])
mac = json.loads((root / "darwin/libSystem.symbols").read_text())
ios = symbol_names(root / "ios/libSystem.symbols") + list(IOS_RUNTIME_EXPORTS)
with (work / "targets").open("w") as rows:
    for row in json.loads((root / "apple-targets.json").read_text())["targets"].values():
        platform = row["platform_version_name"]
        names = ios if row["family"] == "ios" else mac["symbols"] | mac["host_imports"]
        stub = darwin_library("libSystem", sorted(names), None, platform, mac["install_name"])
        (work / f"{platform}.tbd").write_text(stub)
        print(row["triple"], platform, row["floor"], file=rows)
PY

printf '%s\n' _hirsel_embed_gate_{bytes,inject,pause_empty_recv,reads} >"$work/controls"
while read -r triple platform floor; do
    for dir in "$shipping" "$gate"; do
        variant=shipping
        if [[ $dir == "$gate" ]]; then variant=gate; fi
        lib=$dir/$triple/libhirsel_core_rt.a
        test "$(llvm-ar t "$lib")" = runtime.o
        llvm-nm -gj --defined-only "$lib" | grep '^_' | sort >"$work/$variant"
        grep -E '^_hirsel_core_(observe_charge|prof_runtime|os_run_recording)$' "$work/$variant" && exit 1
        "$ld" -dylib -arch arm64 -platform_version "$platform" "$floor" "$floor" \
            -fatal_warnings -fixup_chains -force_load "$lib" "$work/$platform.tbd" -o "$work/test.dylib"
    done
    sort "$work/shipping" "$work/controls" | cmp "$work/gate" -
    echo "$triple linked both archives, only the four gate controls differ"
done <"$work/targets"
