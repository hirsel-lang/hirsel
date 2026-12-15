#!/bin/bash
# Source in the build step so Cargo and the Store linker inherit the deployment floor.
set -euo pipefail
apple=$(python3 tools/buck2/apple_records.py macos deployment_env floor)
read -r deployment_env floor <<< "$apple"
export "$deployment_env=$floor"
rustup toolchain install --no-self-update
cargo fetch --locked
python3 tools/buck2/bootstrap_config_exporter.py --projections
python3 tools/buck2/bootstrap_llvm.py
sdk=$(xcrun --sdk macosx --show-sdk-path)
printf -- '-isysroot\n"%s"\n' "$sdk" > tools/buck2/toolchains/llvm-files/bin/clang.cfg
export LLVM_SYS_231_PREFIX="$GITHUB_WORKSPACE/tools/buck2/toolchains/llvm-files"
