#!/bin/bash
# Source in the build step so Cargo and the Store linker inherit the deployment floor.
set -euo pipefail
apple=$(python3 tools/buck2/apple_records.py macos deployment_env floor)
read -r deployment_env floor <<< "$apple"
export "$deployment_env=$floor"
rustup toolchain install --no-self-update
cargo fetch --locked
python3 -c 'from tools.lib import hcfg; hcfg.refresh(hcfg.default_projection_path())'
python3 tools/buck2/bootstrap_llvm.py
sdk=$(xcrun --sdk macosx --show-sdk-path)
export LLVM_SYS_231_PREFIX="$GITHUB_WORKSPACE/tools/buck2/toolchains/llvm-files"
printf -- '-isysroot\n"%s"\n' "$sdk" > "$LLVM_SYS_231_PREFIX/bin/clang.cfg"
