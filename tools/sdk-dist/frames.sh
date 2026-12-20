#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
repo=$PWD
cli=$(realpath "${1:?expected hirsel-sdk-dist}")
hirsel=$(realpath "$(command -v "${HIRSEL:-hirsel}")")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp tools/sdk-dist/frames.hdata "$work/hirsel.hdata"
cp tools/sdk-dist/frames.hirsel "$work/main.hirsel"
cp core/programs/runner/tests/codec_frames.hirsel "$work/"
cd "$work"
"$hirsel" build . --grant Stdout --entry local/sdk_frames@1/frames/ts_frame_describe -o describe
./describe >frame.bin
"$cli" sdk generate ts frame.bin 16777216 frame/api
node "$repo/tools/sdk-dist/frames.test.mjs"
"$hirsel" build . --grant Stdin --entry local/sdk_frames@1/main/main -o compare
./compare <frames.bin
echo 'PASS Runner checked 10000 generated frames'
