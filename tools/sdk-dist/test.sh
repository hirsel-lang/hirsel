#!/usr/bin/env bash
set -euo pipefail
pkg=${1:?expected staged CLI directory}
for law in evaluator/mcp_schema/http_defaults_have_a_separate_input_type \
    evaluator/mcp_schema/place_describe_generates_typed_entries \
    sdk_describe/describe_launch_refuses_invalid_limits_and_grants \
    sdk_describe/http_fields_decode_runner_tuples \
    sdk_cli/scalar_bundle_budget sdk_cli/refuse_truncated_apple_inputs \
    sdk_cli/candidate_must_register_the_staged_products \
    archive/link_failure_cleans_the_executable_stage catalog/signed_transaction; do
    "${HIRSEL:-hirsel}" test "$pkg" --exact "local/sdk_dist@1/$law" --test-timeout 300 -j 2
done
