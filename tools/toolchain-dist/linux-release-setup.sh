#!/bin/bash
# Sourced by the Linux release and reproducibility builds inside manylinux.
dnf -y install bubblewrap dpkg zstd
git config --global --add safe.directory /src
HIRSEL_BIN=$(tools/compiler-cycle native)
export HIRSEL_BIN
HIRSEL_CONFIG_EXPORTER=$(tools/compiler-cycle config-exporter)
export HIRSEL_CONFIG_EXPORTER
bolt_tools_dir="${HIRSEL_BOLT_TOOLS_DIR:-/tmp/hirsel-bolt-tools}"
bolt_tools_sha="$(tools/native-toolchain/install --bolt-tools-sha)"
if [[ ! -x "$bolt_tools_dir/bin/llvm-bolt" || ! -f "$bolt_tools_dir/.sha256" || "$(cat "$bolt_tools_dir/.sha256")" != "$bolt_tools_sha" ]]; then
  rm -rf "$bolt_tools_dir"
  tools/native-toolchain/install --bolt-tools "$bolt_tools_dir"
  printf '%s\n' "$bolt_tools_sha" > "$bolt_tools_dir/.sha256"
fi
export PATH="$bolt_tools_dir/bin:$PATH"
