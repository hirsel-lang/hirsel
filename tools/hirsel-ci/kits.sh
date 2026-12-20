#!/usr/bin/env bash
set -euo pipefail
target=${1:?expected a runtime target}
compiler=${2:?expected the matching host compiler}
cd runtime
# shellcheck source=runtime/inputs.sh
source inputs.sh
inputs=()
runtime_inputs "$target" ordinary
cd ..
dir=.seed/$target
mkdir -p .seed
mkdir "$dir"
cp "$compiler" "$dir/hirsel"
dest="$dir/kit.tar"
hirsel-ci kit "--target=$target" "$dir/hirsel" "$dest" "${inputs[@]/#/runtime/}" > "$dest.log"
cat "$dest.log"
pin=$(sed -n 's/^.*manifest-sha256=//p' "$dest.log")
hirsel-ci verify-kit "$dest" "$pin" "--target=$target"
tar -xf "$dest" -C "$dir"
cmp "$dir/hirsel" "$dir/bin/hirsel"
hirsel-ci notices "$dir/bin/hirsel" "$dir"/lib/*/*.a > "$dir/NOTICES.md"
cat "$dir/NOTICES.md"
