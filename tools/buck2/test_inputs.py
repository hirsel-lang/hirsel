"""Repository inputs read by Rust test binaries at runtime."""

REVIEWED_HTTP1 = {"HIRSEL_REVIEWED_HTTP1": "//tools/decoder-fuzz:http1"}

TEST_FILES_ENV = {
    "hirsel-cli-launcher-unittest": {
        "HIRSEL_DEV_TEST_DRIVER": "//:hirsel-compiler-pair[hirsel]",
        "HIRSEL_DEV_TEST_PLANS": "//:hirsel-compiler-pair[hirsel-plans]",
        "HIRSEL_PLACE_TEST_INSTALL": "//:place-test-install",
        "HIRSEL_TEST_SUPERVISOR": "//:toolchain-helpers[supervisor]",
        "HIRSEL_PLACE_TEST_HOST": "//:toolchain-helpers[platform_main]",
        "HIRSEL_FLEET_TEST_CONTROL": "//:toolchain-helpers[fleet_control]",
    },
    "hirsel-core-rt-test-compiler_input": {
        "HIRSEL_COMPILER_WORKER": "//:hirsel-compiler-pair[hirsel]",
        "HIRSEL_OS_WORKER": "//:hirsel-compiler-pair[hirsel-os-worker]",
        "HIRSEL_OS_WORKER_PIN": "//:hirsel-compiler-pair[hirsel-os-worker.pin]",
        "HIRSEL_GUEST_PIN": "//:hirsel-compiler-pair[guest-pin]",
    },
    "hirsel-compiler-unittest": {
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
    "hirsel-core-ir-unittest": ["proofs/core-ir/OwnSoundness/ProgFixture.lean"],
}
