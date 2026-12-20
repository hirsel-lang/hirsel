#!/usr/bin/env bash
set -euo pipefail
export HIRSEL
HIRSEL=$(realpath "$(command -v "${HIRSEL:-hirsel}")")
install_test() (
    umask 077
    cli=$(realpath "${1:?expected hirsel-sdk-dist}")
    kit=$(dirname "$cli")
    sdk=$(realpath "$(dirname "$0")")
    runtimes=${3:+$(realpath "$3")}
    scratch=
    if [[ -z ${2:-} ]]; then scratch=$(mktemp -d); fi
    cd "${2:-$scratch}"
    test -z "$(ls -A)"
    trap 'rm -f keys/record.der wrong/record.der; if [[ -n $scratch ]]; then rm -rf -- "$scratch"; fi' EXIT
    (cd "$sdk" && "$HIRSEL" config export host-inventory-v1.hdata --json) >inventory.json
    cp -R "$sdk/../toolchain-dist/ready" ready
    for i in 1 2 3; do
        clang-21 -Wall -Wextra -Werror "-DVERSION=\"1.0.$i\"" "$sdk/candidate.c" -o "candidate-$i"
    done
    for pair in linux_x86_64:x86_64-unknown-linux-gnu linux_arm64:aarch64-unknown-linux-gnu darwin_arm64:aarch64-apple-darwin; do
        archive=libhirsel_rt_${pair%:*}.a
        if [[ -n $runtimes ]]; then cp "$runtimes/$archive" .
        else printf %s "${pair#*:}" >"$archive"; fi
    done
    install -m500 "$cli" sdk
    install -m500 "$kit/hirsel-candidate" signer
    install -m500 "$kit/hirsel-install-mirror" mirror
    pins=()
    for tool in "$PWD/sdk" "$kit/hirsel-release" "$PWD/signer" "$HIRSEL" /usr/bin/{chmod,ln,readlink,stat,env}; do
        hash=$(sha256sum <"$tool")
        pins+=("$tool" "${hash%% *}")
    done
    "$HIRSEL" build ready --frozen --entry local/ready_cut@1/main/install_profiles --dir . --grant Stderr -o profiles
    ./profiles "$PWD" "${pins[@]}"
    grant=$(cat grant)
    "$HIRSEL" build ready --frozen --entry local/ready_cut@1/main/install_test --dir . --grant Tasks \
        --grant Stderr --grant Stdout --grant "Exec=$grant" -o check
    ./check "--hirsel-exec=$grant" "$PWD"
)
if [[ ${1:-} == --install ]]; then
    shift
    install_test "$@"
    exit
fi
sdk=$(realpath -m "${1:?expected a fresh build directory}")
tools/sdk-dist/build.sh "$sdk"
# Simulated filesystem laws use the compiler test runtime.
(cd "$sdk/source" && "$HIRSEL" test cli --all --grant Tasks --frozen --rerun --no-cache-write -j 2 --test-timeout 300) 2>&1 |
    tee "$sdk/laws.log"
# Check that the staged tests and their simulated filesystem cases actually ran.
for law in evaluator/mcp_schema/http_defaults_have_a_separate_input_type \
    evaluator/mcp_schema/place_describe_generates_typed_entries \
    evaluator/mcp_schema/place_client_files_match_runtime \
    sdk_describe/describe_launch_refuses_invalid_limits_and_grants \
    sdk_describe/http_fields_decode_runner_tuples \
    sdk_cli/scalar_bundle_budget sdk_cli/refuse_truncated_apple_inputs \
    sdk_cli/candidate_must_register_the_staged_products \
    archive/{activation_and_rollback,archive_stage,cache_maintenance,manager_initialization} \
    archive/link_failure_cleans_the_executable_stage catalog/signed_transaction \
    catalog/signed_release_fixture_table catalog/trust_and_record_are_bound_to_root_tag_and_payload \
    catalog/channel_slots_and_unknown_scope_duplicates_are_checked \
    catalog/selection_checks_version_identity_host_and_targets \
    sdk_describe/{rust_kernel_publication,sdk_publication,swift_package_publication}; do
    grep -Fq "pass executed local/sdk_dist@1/$law " "$sdk/laws.log"
done
install_test "$sdk/hirsel-sdk-dist"
if [[ -z ${HIRSEL_CONFIG_PROJECTIONS:-} ]]; then python3 -B tools/lib/hdata.py; fi
HIRSEL_RELEASE_TOOL="$sdk/hirsel-release" python3 -B tools/toolchain-dist/fixtures/verification.py --catalog
