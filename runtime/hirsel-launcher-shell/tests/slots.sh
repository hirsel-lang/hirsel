#!/usr/bin/env bash
set -euo pipefail
out=$(realpath "${2:?pass a directory with linked host fixtures}")
t=${3:?pass linux-x86_64 or linux-arm64}
bash "$(dirname "$0")/build_slots.sh" "$@"
(
    mkdir "$out/$t.fixture"
    cd "$out/$t.fixture"
    mkdir -p lsp/std@1/src libexec/hirsel cache/hirsel/packages
    install -m500 /bin/true lsp/hirsel-lsp
    install -m500 /bin/dash libexec/hirsel/helper
    export XDG_RUNTIME_DIR="$PWD" XDG_CACHE_HOME="$PWD/cache"
    if [[ $t == linux-arm64 ]]; then
        qemu-aarch64-static "$out/$t.consumer"
    else
        "$out/$t.consumer"
    fi
)
