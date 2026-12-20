#!/usr/bin/env bash
# Stage the checked workspace without writing generated files or sibling
# sources into the checkout. The ELF consumer also uses this reader kit.
stage_runtime_workspace() {
    mkdir "$work/runtime"
    cp -R hirsel* "$work/runtime/"
    if [[ -n ${HIRSEL_LIBRARIES:-} ]]; then
        libraries=$(realpath "$HIRSEL_LIBRARIES")
    else
        git -C .. archive 393fe697 core/core core/std | tar -x -C "$work"
        cp ../core/std/sim/world.hirsel "$work/core/std/sim/"
        libraries=$work/core
    fi
}

if [[ ${BASH_SOURCE[0]} == "$0" ]]; then
    set -euo pipefail
    cd "$(dirname "$0")/.."
    work=$(mktemp -d)
    trap 'rm -rf -- "$work"' EXIT
    stage_runtime_workspace
    cd "$work"
    "${HIRSEL:-$HOME/.hirsel/bin/hirsel}" test --workspace runtime --locked --laws --rerun \
        --libraries "$libraries" --test-cache "$work/tests" -j 2 --test-timeout 300
fi
