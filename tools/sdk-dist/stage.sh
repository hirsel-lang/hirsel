#!/usr/bin/env bash
set -euo pipefail
work=$(realpath -m "${1:?expected a fresh workspace path}")
cd "$(dirname "$(realpath "$0")")/../.."
mkdir "$work"
app="$work/cli"
if [[ -z ${RT_BUILD:-} ]]; then
    # Keep compiler intermediates out of the source tree and the SDK workspace.
    mkdir "$work/builder"
    cp -RL compiler/{hirsel-runtime-build,hirsel-macho-input,hirsel-source} "$work/builder/"
    (
        cd "$work/builder"
        echo 'pkg_v1.Workspace(members: ["hirsel-runtime-build", "hirsel-macho-input", "hirsel-source"])' >hirsel.hcfg
        "${HIRSEL:-hirsel}" lock . --offline
        "${HIRSEL:-hirsel}" build hirsel-runtime-build --frozen --no-debug-bundle -o rt-build
        mv rt-build ..
    )
    export RT_BUILD=$work/rt-build
fi
bash tools/sdk-dist/host.sh "$work"
mkdir "$app"
cp -RL core/net_client "$work/net_client"
if [[ ${2:-} == hirsel-release ]]; then
    echo 'pkg_v1.Workspace(members: ["cli", "net_client", "pack-ops"])' > "$work/hirsel.hcfg"
    cp tools/sdk-dist/release.hcfg "$app/hirsel.hcfg"
    cp tools/sdk-dist/{release,release_sign,release_docs}.hirsel compiler/hirsel-cli-args/ed25519_core.hirsel \
        tools/distribution/archive.hirsel tools/self-hosting/hirsel_install_{catalog,online,statements}.hirsel "$app/"
    (cd "$work" && "${HIRSEL:-hirsel}" lock . --offline)
    exit 0
fi
cp -RL compiler/hirsel-macho-input "$work/"
cat tools/sdk-dist/macho.hirsel >> "$work/hirsel-macho-input/archive.hirsel"
echo 'pkg_v1.Workspace(members: ["cli", "release", "install", "net_client", "pack-ops", "hirsel-macho-input"])' > "$work/hirsel.hcfg"
cp tools/sdk-dist/{cli.hcfg,archive_check.hirsel,main.hirsel,approval.hirsel,release.hirsel,release_sign.hirsel,release_docs.hirsel,publication.hirsel,live.hirsel,probe.hirsel,bundles.hirsel,*_laws.hirsel} "$app/"
# Embed the signed fixture corpus in test sources only. The test runner has no host filesystem grant.
for fixture in corpus oracle; do
    printf '\nconst %s_DATA: String = "%s"\n' "$(echo "$fixture" | tr '[:lower:]' '[:upper:]')" \
        "$(base64 <"tools/distribution/fixtures/$fixture.json" | tr -d '\n')" >> "$app/statement_laws.hirsel"
done
mv "$app/cli.hcfg" "$app/hirsel.hcfg"
cp compiler/hirsel-cli-args/ed25519_core.hirsel tools/distribution/*.hirsel tools/sdk-bindings/*.hirsel \
    tools/sdk-compute/{loader,loader_laws,templates}.hirsel \
    tools/self-hosting/{prepared_sdk_manifest,prepared_sdk_publish,prepared_sdk_web,hirsel_install_catalog,hirsel_install_online,hirsel_install_statements,hirsel_install_transaction}.hirsel \
    core/programs/runner/runner-manifest.hirsel \
    compiler/hirsel-guest-eval/{mcp_schema,mcp_schema_laws,sdk_*,compute_parity_plan,compute_parity_plan_laws}.hirsel "$app/"

mkdir "$work/install"
cp tools/sdk-dist/install.hcfg "$work/install/hirsel.hcfg"
cp tools/sdk-dist/mirror.hirsel "$app"/{live,probe,ed25519_core,archive,assemble,dir_access,regular,maintenance,host,transaction,hirsel_install_catalog,hirsel_install_online,hirsel_install_statements,hirsel_install_transaction}.hirsel "$work/install/"
mkdir "$work/release"
cp tools/sdk-dist/release.hcfg "$work/release/hirsel.hcfg"
cp "$app"/{release,release_sign,release_docs,ed25519_core,archive,hirsel_install_catalog,hirsel_install_online,hirsel_install_statements}.hirsel "$work/release/"
(cd "$work" && "${HIRSEL:-hirsel}" lock . --offline)
