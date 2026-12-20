#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
cli=$(realpath "${1:?expected hirsel-sdk-dist}")
shift
hirsel=$(realpath "$(command -v "${HIRSEL:-hirsel}")")
: "${HIRSEL_CONFIG_EXPORTER:?set the path of the native config exporter}"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# The compiler grants private work cursors only to its own core sources.
revision=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["commit"])' "$(dirname "$hirsel")/hirsel-build.json")
git archive "$revision" core/core | tar -x -C "$work"
mkdir "$work/core/tools"
cp core/tools/*.py "$work/core/tools/"
ln -s "$PWD"/{Cargo.toml,docs,tools} "$work/"
ln -s "$PWD"/core/{programs,std,vendor} "$work/core/"
python3 -B "$work/core/tools/client_corpus.py" --compiler "$hirsel" --sdk-dist "$cli" --check "$@"
