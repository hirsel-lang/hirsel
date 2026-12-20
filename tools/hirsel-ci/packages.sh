#!/usr/bin/env bash
set -euo pipefail
test ! -e .hirsel-ci-inputs
cp -R /opt/hirsel/ci-inputs .hirsel-ci-inputs
git diff --exit-code -- compiler/hirsel-os-worker/bundled_std.hirsel
hirsel-ci prepare-locks
hirsel-ci stage
hirsel-ci lint
hirsel-ci fmt
hirsel-ci check
hirsel-ci test
