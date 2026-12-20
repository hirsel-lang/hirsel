# shellcheck shell=bash
export src
src=$(realpath ../../..)
export kit=$kits/linux-x86_64 builder=$build/rt-build direct=$out/direct
export cli=$kit/hirsel
export abi=$src/runtime/hirsel-direct-shells/tests/abi.inc
export model=$src/runtime/hirsel-crash-model wal=$src/core/programs/store/corpus/format-25/directory/j-4
