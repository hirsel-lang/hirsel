#!/usr/bin/env bash
# Direct adapter primitives for operator enrollment. Keep only the MAC and
# Edwards rows. The unified runtime already provides SHA-512 and field ops.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p .build/runtime/operator
git -C ../.. archive 42318ff09345b3039af8a527e374b430d3115bfb:runtime/hirsel-direct-shells/bare \
    {edwards,scalar,hash,mac}.hirsel | tar -x -C .build/runtime/operator
sed -i 's/compress(/pack_compress(/g; /pub fn hirsel_core_transcript_hash/,$d' .build/runtime/operator/hash.hirsel
sed -i '$d' .build/runtime/operator/hash.hirsel
sed -i 's/acquire(cfg)/lock(cfg + 80)/g; s/release(cfg)/unlock(cfg + 80)/g; s/c\.hirsel_core_/hirsel_core_/g; /pub fn hirsel_core_secret_narrow/,$d' .build/runtime/operator/mac.hirsel
sed -i '$d' .build/runtime/operator/mac.hirsel
cp native/{operator,mldsa}.hirsel .build/runtime/operator/
sed -i -E 's/\b(denied|sha512_iv)\b/pack_\1/g' .build/runtime/operator/*.hirsel
