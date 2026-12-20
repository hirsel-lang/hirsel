#!/bin/bash
# Sourced by the Linux release and reproducibility builds inside manylinux.
dnf -y install bubblewrap dpkg zstd
git config --global --add safe.directory /src
HIRSEL_BIN=$(tools/compiler-cycle native)
export HIRSEL_BIN
HIRSEL_CONFIG_EXPORTER=$(tools/compiler-cycle config-exporter)
export HIRSEL_CONFIG_EXPORTER
