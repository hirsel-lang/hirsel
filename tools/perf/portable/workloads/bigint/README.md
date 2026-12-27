# Big integer arithmetic

This workload compares the public `hirsel.ai/bigint` package at commit `773ad8c6f4913591d1b32358d467e5c849eb6ca8` with libtommath v1.3.0 at commit `95d80fd8229d05dd6cb4ec88bc8d4f5377ff00ef`. The package archive is pinned by SHA-256 in `hirsel/hirsel.hdata` and is built from that commit. The native peer uses `cc -O3 -DNDEBUG -march=x86-64-v3`.

Each row generates the same deterministic little-endian 32-bit limbs from fixed salts, preloads operands, reuses result storage, and times only the operation loop. Both engines return `bits`, `last`, and `units`. Setup compares all three fields before timing. `mul` covers schoolbook and Karatsuba widths, `div` divides 2n limbs by n limbs, `print` measures decimal output, and `parse` measures decimal input. The public package documents truncating signed division and value-dependent timing. This workload does not use secrets.
