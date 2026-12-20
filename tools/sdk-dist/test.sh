#!/usr/bin/env bash
set -euo pipefail
export HIRSEL=${HIRSEL:-hirsel}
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
tools/sdk-dist/install.test.sh "$sdk/hirsel-sdk-dist"
if [[ -z ${HIRSEL_CONFIG_PROJECTIONS:-} ]]; then python3 -B tools/lib/hcfg.py; fi
HIRSEL_RELEASE_TOOL="$sdk/hirsel-release" python3 -B -m unittest discover -s tools/toolchain-dist -p test_catalog.py
