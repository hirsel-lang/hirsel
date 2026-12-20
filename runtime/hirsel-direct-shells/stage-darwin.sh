#!/usr/bin/env bash
set -euo pipefail
umask 077
kit=$(realpath "${1:?prepared Linux x86_64 CLI directory}")
exec "$(dirname "$(realpath "$0")")/build.sh" "$kit" "$kit/hirsel" --stage-darwin \
    "$(realpath "${2:?Darwin output directory}")" "$(realpath "${3:?pinned Zig libSystem.tbd}")" \
    "$(realpath "${4:?pinned Linux x86_64 static ld.lld}")"
