"""Repository inputs read by Rust test binaries at runtime."""

REVIEWED_HTTP1 = {"HIRSEL_REVIEWED_HTTP1": "//tools/decoder-fuzz:http1"}

FAULT_LAW_FILES = {
    "HIRSEL_PLACE_FAULT_INSTALL": "//:place-fault-install",
    "HIRSEL_DEV_FAULT_CACHE": "//:dev-fault-cache",
    "HIRSEL_DEV_FAULT_RUNTIME": "//:runtime-fault-pic",
}

TEST_FILES_ENV = {
    "hirsel-sdk-unittest": {
        "HIRSEL_SDK_NODE": "//tools/buck2:sdk-node[bin/node]",
        "HIRSEL_SDK_TYPESCRIPT": "//tools/buck2:sdk-typescript",
    },
    "hirsel-core-driver-unittest": {
        "HIRSEL_LINK_TEST_AARCH64_RUNTIME": "//:hirsel-core-rt-archives[aarch64]",
        "HIRSEL_CORE_RT_RECORD_ARCHIVE": "//:runtime-record-pic",
        "HIRSEL_REQUEST_TEST_HARNESS": "//:hirsel-cli-unittest-harness",
        "HIRSEL_PROF_HELPER": "//:hirsel-prof-bin-hirsel-prof",
        "HIRSEL_CORE_RT_SCRIPTED_ARCHIVE": "//:core-scripted-runtime-pic",
        "HIRSEL_PLACE_TEST_INSTALL": "//:place-test-install",
    },
    "hirsel-cli-test-remote_test": {
        "HIRSEL_DEV_TEST_DRIVER": "//:hirsel-cli-bin-hirsel",
        "HIRSEL_LINK_KIT": "//tools/buck2/native-toolchain:kit",
        "HIRSEL_CORE_RT_ARCHIVE": "//:runtime-contained-pic",
        "HIRSEL_CORE_RT_RECORD_ARCHIVE": "//:runtime-record-pic",
    },
    "hirsel-cli-test-native_roots": {"HIRSEL_DEV_TEST_DRIVER": "//:hirsel-cli-bin-hirsel"},
    "hirsel-cli-test-cli_dx": {
        "HIRSEL_CORE_RT_ARCHIVE": "//:runtime-contained-pic",
        "HIRSEL_EXPLAIN_HELPER": "//:toolchain-helpers[explain]",
    },
    "hirsel-cli-unittest": FAULT_LAW_FILES | {
        "HIRSEL_DEV_TEST_DRIVER": "//:hirsel-compiler-pair[hirsel]",
        # The plans and OS worker beside HIRSEL_DEV_TEST_DRIVER, as an installation holds them.
        "HIRSEL_DEV_TEST_PLANS": "//:hirsel-compiler-pair[hirsel-plans]",
        "HIRSEL_DEV_TEST_PLANS_PIN": "//:hirsel-compiler-pair[hirsel-plans.pin]",
        "HIRSEL_DEV_TEST_OS_WORKER": "//:hirsel-compiler-pair[hirsel-os-worker]",
        "HIRSEL_DEV_TEST_OS_WORKER_PIN": "//:hirsel-compiler-pair[hirsel-os-worker.pin]",
        "HIRSEL_DEV_TEST_CACHE": "//:dev-fixture-cache",
        "HIRSEL_REQUEST_TEST_HARNESS": "//:hirsel-cli-unittest-harness",
        "HIRSEL_CORE_RT_SCRIPTED_ARCHIVE": "//:core-scripted-runtime-pic",
        "HIRSEL_PLACE_TEST_NODE": "//tools/buck2:sdk-node[bin/node]",
        "HIRSEL_PLACE_TEST_INSTALL": "//:place-test-install",
        "HIRSEL_TEST_SUPERVISOR": "//:toolchain-helpers[supervisor]",
        "HIRSEL_PLACE_TEST_HOST": "//:toolchain-helpers[platform_main]",
        "HIRSEL_EXPLAIN_HELPER": "//:toolchain-helpers[explain]",
        "HIRSEL_PACK_HOST_TEST_HELPER": "//:hirsel-cli-bin-hirsel-pack-host",
    },
    "hirsel-cli-operator-unittest": {
        "HIRSEL_NATIVE_CLI_DIR": "toolchains//:hirsel-native",
        "HIRSEL_DEV_TEST_DRIVER": "//:hirsel-compiler-pair[hirsel]",
        # The plans and OS worker beside HIRSEL_DEV_TEST_DRIVER, as an installation holds them.
        "HIRSEL_DEV_TEST_PLANS": "//:hirsel-compiler-pair[hirsel-plans]",
        "HIRSEL_DEV_TEST_PLANS_PIN": "//:hirsel-compiler-pair[hirsel-plans.pin]",
        "HIRSEL_DEV_TEST_OS_WORKER": "//:hirsel-compiler-pair[hirsel-os-worker]",
        "HIRSEL_DEV_TEST_OS_WORKER_PIN": "//:hirsel-compiler-pair[hirsel-os-worker.pin]",
        "HIRSEL_CORE_RT_ARCHIVE": "//:runtime-contained-pic",
    },
    "hirsel-cli-launcher-unittest": {
        "HIRSEL_NATIVE_CLI_DIR": "toolchains//:hirsel-native",
        "HIRSEL_DEV_FAULT_RUNTIME": "//:runtime-fault-pic",
        "HIRSEL_DEV_TEST_DRIVER": "//:hirsel-compiler-pair[hirsel]",
        # The plans, OS worker and packed-place tool beside HIRSEL_DEV_TEST_DRIVER, as an installation holds them.
        "HIRSEL_DEV_TEST_PLANS": "//:hirsel-compiler-pair[hirsel-plans]",
        "HIRSEL_DEV_TEST_PLANS_PIN": "//:hirsel-compiler-pair[hirsel-plans.pin]",
        "HIRSEL_DEV_TEST_OS_WORKER": "//:hirsel-compiler-pair[hirsel-os-worker]",
        "HIRSEL_DEV_TEST_OS_WORKER_PIN": "//:hirsel-compiler-pair[hirsel-os-worker.pin]",
        "HIRSEL_DEV_TEST_PACKED_PLACE": "//:hirsel-compiler-pair[hirsel-packed-place]",
        "HIRSEL_DEV_TEST_PACKED_PLACE_PIN": "//:hirsel-compiler-pair[hirsel-packed-place.pin]",
        "HIRSEL_REQUEST_TEST_HARNESS": "//:hirsel-cli-unittest-harness",
        "HIRSEL_CORE_RT_SCRIPTED_ARCHIVE": "//:core-scripted-runtime-pic",
        "HIRSEL_PLACE_TEST_NODE": "//tools/buck2:sdk-node[bin/node]",
        "HIRSEL_PLACE_TEST_INSTALL": "//:place-test-install",
        "HIRSEL_TEST_SUPERVISOR": "//:toolchain-helpers[supervisor]",
        "HIRSEL_PLACE_TEST_HOST": "//:toolchain-helpers[platform_main]",
        "HIRSEL_EXPLAIN_HELPER": "//:toolchain-helpers[explain]",
        "HIRSEL_PACK_HOST_TEST_HELPER": "//:hirsel-cli-bin-hirsel-pack-host",
        "HIRSEL_FLEET_TEST_CONTROL": "//:toolchain-helpers[fleet_control]",
        "HIRSEL_FLEET_TEST_JANITOR": "//:toolchain-helpers[fleet_janitor]",
    },
    "hirsel-core-rt-test-compiler_input": {
        "HIRSEL_COMPILER_WORKER": "//:hirsel-compiler-pair[hirsel]",
        "HIRSEL_OS_WORKER": "//:hirsel-compiler-pair[hirsel-os-worker]",
        "HIRSEL_OS_WORKER_PIN": "//:hirsel-compiler-pair[hirsel-os-worker.pin]",
    },
    "hirsel-compiler-unittest": {
        "HIRSEL_CORE_RT_ARCHIVE": "//:runtime-contained-pic",
        "HIRSEL_COMPILER_WORKER": "//:hirsel-compiler-pair[hirsel]",
        "HIRSEL_READ_SOURCE_WORKER": "//:hirsel-read-source",
        "HIRSEL_OS_WORKER": "//:hirsel-compiler-pair[hirsel-os-worker]",
        "HIRSEL_OS_WORKER_PIN": "//:hirsel-compiler-pair[hirsel-os-worker.pin]",
        # The guest producer beside HIRSEL_COMPILER_WORKER, as an installation holds it.
        "HIRSEL_GUEST_WORKER": "//:hirsel-compiler-pair[hirsel-guest]",
        "HIRSEL_GUEST_MANIFEST": "//:hirsel-compiler-pair[hirsel-guest.manifest]",
        "HIRSEL_GUEST_PROVIDERS": "//:hirsel-compiler-pair[hirsel-guest.providers]",
        "HIRSEL_GUEST_PIN": "//:hirsel-compiler-pair[guest-pin]",
    },
    "hirsel-cli-test-sdk_manifest": {
        "HIRSEL_PLACE_TEST_INSTALL": "//:place-test-install",
        "HIRSEL_SWIFT_LINK_KIT": "//tools/buck2/native-toolchain:kit",
        "HIRSEL_SWIFT_MAC_RUNTIME": "//:hirsel-core-rt-archives[aarch64-apple-darwin]",
        "HIRSEL_SWIFT_MAC_EMBED": "//:hirsel-core-rt-embed-archives[aarch64-apple-darwin]",
        "HIRSEL_SWIFT_IOS_EMBED": "//:hirsel-core-rt-ios-embed-archives",
    },
}

# What each crate's tests read at run time outside their crate: repository
# paths they reach from CARGO_MANIFEST_DIR. A test runs from the project root
# and sees only its declared inputs on the pool. Those inputs are part of its
# cached verdict's key.
RUNTIME_DATA = {}

# What a test binary reads at run time from its own crate, beyond the non-Rust
# files in its own directory (`src/` or `tests/<name>/`: snapshots, ratchets
# and goldens), which it always carries. No binary carries its crate's other
# files: editing one binary's tests, or a crate's library source, must not
# invalidate another binary's passing verdicts. A source change still reruns
# every test whose harness it changes.
DOC_REGISTRY = "docs/gated-documents.txt"


TEST_DATA = {
    "hirsel-native-link-unittest": ["//tools/target-shell:aarch64-unknown-linux-gnu.s", "//tools/target-shell:shell.ld"],
    "hirsel-sdk-unittest": ["crates/hirsel-sdk/client/protocol/**"],
    "hirsel-core-ir-unittest": ["proofs/core-ir/OwnSoundness/ProgFixture.lean"],
    "hirsel-core-diag-unittest": ["docs/spec/**", "crates/hirsel-core-syntax/src/**", "crates/hirsel-core-resolve/src/**", "crates/hirsel-core-front/src/**"],
    "hirsel-pkg-unittest": ["crates/hirsel-reviewed-corpus/fixtures/archive.json"],
    "hirsel-core-driver-unittest": [
        "core/programs/hirsel.lock", "core/programs/hirsel.test.lock", "core/programs/toolchain-packages.hcfg",
        "core/programs/**/hirsel.hcfg", "core/programs/**/*.hirsel",
        "core/programs/**/*.a", "core/programs/**/*.wasm",
        "core/vendor/**", "core/programs/store-crash/*.hirsel", "core/programs/store-crash/hirsel.hcfg", "core/programs/jwtbind/*.hirsel", "core/programs/jwtbind/hirsel.hcfg", "core/programs/platform/*.hirsel", "core/programs/platform/hirsel.hcfg", "crates/hirsel-config-schema/schemas/*.hirsel", "crates/hirsel-config-schema/rules/*", "core/programs/registry_policy/policy-schema.hirsel",
        "core/tools/store_tests.py", "core/tools/case_progress.py", "core/tools/std_native.py",
        "core/tools/contract_exec.py", "core/tools/std_contracts.py", "tools/loopback_peer.py", "core/core/**", "core/programs/ffi_laws/**", "core/programs/wasm_laws/**", "core/programs/checkbox_rules/**", "core/programs/wasm_numbers/**", "core/front/**", "core/std/**", "core/programs/m1/**", "core/programs/m2b/**", "core/programs/store/*.hirsel", "core/programs/claim_rule/*.hirsel", "core/programs/runner/*.hirsel", "core/programs/runner/fixtures/**", "core/programs/runner/observe/*.hirsel", "core/programs/runner/refusals/*.hirsel", "core/programs/runner/tests/*.hirsel", "core/programs/store/hirsel.hcfg", "core/programs/claim_rule/hirsel.hcfg", "core/programs/runner/hirsel.hcfg", "core/langarena/**/*.hirsel", "core/HOOK-ALLOWLIST", "crates/hirsel-core-rt/include/**"],
    "hirsel-cli-test-remote_test": ["core/core/**", "core/std/**"],
    "hirsel-cli-test-cli_dx": ["core/core/**", "core/std/**"],
    "hirsel-cli-unittest": ["core/programs/store/refusals/*.hirsel", "core/programs/runner_driver/**",
        "core/vendor/**", "core/programs/platform/*.hirsel", "core/programs/platform/hirsel.hcfg",
        "core/tools/store_tests.py", "core/tools/case_progress.py", "core/tools/std_native.py",
        "core/tools/contract_exec.py", "core/tools/std_contracts.py", "tools/loopback_peer.py", "core/core/**", "core/programs/ffi_laws/**", "core/programs/wasm_laws/**", "core/front/**", "core/std/**", "core/programs/m1/**", "core/programs/m2b/**", "core/programs/store/*.hirsel", "core/programs/claim_rule/*.hirsel", "core/programs/runner/*.hirsel", "core/programs/runner/fixtures/**", "core/programs/runner/observe/*.hirsel", "core/programs/runner/refusals/*.hirsel", "core/programs/runner/tests/*.hirsel", "core/programs/store/hirsel.hcfg", "core/programs/claim_rule/hirsel.hcfg", "core/programs/runner/hirsel.hcfg", "core/HOOK-ALLOWLIST", "crates/hirsel-core-rt/include/**"],
    "hirsel-cli-operator-unittest": [
        "core/core/**", "core/std/**",
        "core/vendor/**", "core/programs/platform/*.hirsel", "core/programs/platform/hirsel.hcfg",
        "core/tools/store_tests.py", "core/tools/case_progress.py", "core/tools/std_native.py",
        "core/tools/contract_exec.py", "core/tools/std_contracts.py",
    ],
    "hirsel-cli-launcher-unittest": [ "core/vendor/**", "core/programs/platform/*.hirsel", "core/programs/platform/hirsel.hcfg",
        # The workspace the live handover law links platform's test closure from: loading it
        # checks every member's manifest and sources.
        "core/programs/hirsel.lock", "core/programs/hirsel.test.lock", "core/programs/*.hcfg",
        "core/programs/**/hirsel.hcfg", "core/programs/**/*.hirsel",
        "core/tools/store_tests.py", "core/tools/case_progress.py", "core/tools/std_native.py",
        "core/tools/contract_exec.py", "core/tools/std_contracts.py", "tools/loopback_peer.py", "core/core/**", "core/programs/ffi_laws/**", "core/programs/wasm_laws/**", "core/front/**", "core/std/**", "core/programs/m1/**", "core/programs/m2b/**", "core/programs/store/*.hirsel", "core/programs/claim_rule/*.hirsel", "core/programs/runner/*.hirsel", "core/programs/runner/fixtures/**", "core/programs/runner/observe/*.hirsel", "core/programs/runner/refusals/*.hirsel", "core/programs/runner/tests/*.hirsel", "core/programs/store/hirsel.hcfg", "core/programs/claim_rule/hirsel.hcfg", "core/programs/runner/hirsel.hcfg", "core/langarena/**/*.hirsel", "core/HOOK-ALLOWLIST", "crates/hirsel-core-rt/include/**"],
    "hirsel-core-driver-test-compute_admission": ["core/core/**", "core/std/**", "core/programs/wasm_laws/**"],
    "hirsel-cli-test-sdk_manifest": ["core/core/**", "core/std/**", "core/programs/store/*.hirsel", "core/programs/store/refusals/*.hirsel", "core/programs/claim_rule/*.hirsel", "core/programs/store/hirsel.hcfg", "core/programs/claim_rule/hirsel.hcfg", "core/programs/runner/*.hirsel", "core/programs/runner/fixtures/**", "core/programs/runner/observe/*.hirsel", "core/programs/runner/refusals/*.hirsel", "core/programs/runner/hirsel.hcfg", "core/programs/runner/tests/*.hirsel", "crates/hirsel-sdk/client/tests/packed_consumer.hirsel", "crates/hirsel-sdk/client/tests/packed_consumer.hcfg"],
}
TEST_DATA["hirsel-core-driver-unittest"] = [
    *TEST_DATA["hirsel-core-driver-unittest"], "crates/hirsel-cli/src/testdata/dev_place.hirsel",
    "compiler/hirsel-source/lex.hirsel", "compiler/hirsel-read-source/content.hirsel", "compiler/hirsel-read-source/archive.hirsel",
    "compiler/hirsel-code-admission/*.hirsel", "compiler/hirsel-code-admission/tests/*.hirsel",
    "tools/tests/native_compute/fixtures/digest/targets.hirsel",
]
