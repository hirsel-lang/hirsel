#!/usr/bin/env bash
# Build the disposable candidate signer with the host compiler on Linux or macOS.
set -euo pipefail
out=${1:?expected a signer output path}
case $out in /*) ;; *) out=$PWD/$out ;; esac
cd "$(dirname "$0")/../.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/candidate"
cp -RL core/net_client "$work/"
cp tools/sdk-dist/candidate.hcfg "$work/candidate/hirsel.hcfg"
cp tools/sdk-dist/{candidate,release_sign}.hirsel compiler/hirsel-cli-args/ed25519_core.hirsel \
    tools/self-hosting/hirsel_install_statements.hirsel "$work/candidate/"
cd "$work"
echo 'pkg_v1.Workspace(members: ["candidate", "net_client"])' >hirsel.hcfg
"${HIRSEL:-hirsel}" lock . --offline
"${HIRSEL:-hirsel}" build candidate --frozen --no-debug-bundle -o "$out"
