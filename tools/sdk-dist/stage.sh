#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
work=${1:?expected a fresh workspace path}
hirsel=${HIRSEL:-hirsel}
mkdir "$work"
app="$work/cli"
pack="$work/pack-ops"
mkdir "$app"
cp -RL crates/hirsel-core-rt/pack-ops "$pack"
cp -RL core/net_client "$work/net_client"
if [[ ${2:-} == hirsel-release ]]; then
    echo 'pkg_v1.Workspace(members: ["cli", "net_client", "pack-ops"])' > "$work/hirsel.hcfg"
    cp tools/sdk-dist/release.hcfg "$app/hirsel.hcfg"
    cp tools/sdk-dist/{release,release_docs}.hirsel compiler/hirsel-cli-args/ed25519_core.hirsel \
        tools/distribution/archive.hirsel tools/self-hosting/hirsel_install_{catalog,online,statements}.hirsel "$app/"
    (cd "$work" && "$hirsel" lock .)
    exit 0
fi
cp -RL compiler/hirsel-macho-input "$work/"
cat tools/sdk-dist/macho.hirsel >> "$work/hirsel-macho-input/archive.hirsel"
cat tools/sdk-dist/native.hirsel >> "$pack/native.hirsel"
cat tools/sdk-dist/beneath.hirsel >> "$pack/pack.hirsel"
"$hirsel" inspect "$pack" --foreign-header local/pack_ops@0/native > "$work/native.h"
clang-21 -std=c11 -O2 -Wall -Wextra -Werror -fPIC -I "$pack" -I "$work" \
    -c tools/sdk-dist/files.c -o "$work/dist-files.o"
archive="$pack/pack-x86_64-unknown-linux-gnu.a"
prior=$(sha256sum "$archive" | cut -d' ' -f1)
clang-21 -std=c11 -O2 -Wall -Wextra -Werror -Wno-unterminated-string-initialization -fPIC -I "$work" -c "$pack/sockets.c" -o "$work/sockets.o"
llvm-ar-21 rcsD "$archive" "$work/sockets.o" "$work/dist-files.o"
digest=$(sha256sum "$archive" | cut -d' ' -f1)
sed -i "s/$prior/$digest/" "$pack/hirsel.hcfg"
echo 'pkg_v1.Workspace(members: ["cli", "net_client", "pack-ops", "hirsel-macho-input"])' > "$work/hirsel.hcfg"
cp tools/sdk-dist/{cli.hcfg,main.hirsel,live.hirsel,probe.hirsel,bundles.hirsel,*_laws.hirsel} "$app/"
mv "$app/cli.hcfg" "$app/hirsel.hcfg"
cp tools/distribution/*.hirsel tools/sdk-bindings/*.hirsel \
    tools/sdk-compute/{loader,loader_laws,templates}.hirsel \
    tools/self-hosting/{prepared_sdk_manifest,prepared_sdk_publish,prepared_sdk_web,hirsel_install_catalog,hirsel_install_online,hirsel_install_statements,hirsel_install_transaction}.hirsel \
    core/programs/runner/runner-manifest.hirsel \
    compiler/hirsel-guest-eval/{mcp_schema,mcp_schema_laws,sdk_*,compute_parity_plan,compute_parity_plan_laws}.hirsel "$app/"
(cd "$work" && "$hirsel" lock .)
