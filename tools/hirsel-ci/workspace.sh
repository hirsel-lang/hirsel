#!/usr/bin/env bash
set -euo pipefail
work=${1:?expected a new relative workspace directory}
mkdir "$work"
cp -R tools/hirsel-ci "$work/ci"
cp -R compiler/hirsel-source "$work/source"
sed -i 's|Toolchain(package: "source"|Path(package: "hirsel.ai/source", path: "../source"|' "$work/ci/hirsel.hcfg"
echo 'pkg_v1.Workspace(members: ["ci", "source"])' >"$work/hirsel.hcfg"
"${HIRSEL:?pass the native CLI}" lock "$work" --offline
