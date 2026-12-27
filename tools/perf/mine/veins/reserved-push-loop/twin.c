#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), base = 1, sum = 0, offsets[64];
    unsigned used = 0;
    for (uint64_t i = 0; i < n; ++i) {
        used = 0;
        uint64_t bits = 0xb162d1f0138130a5ULL;
        while (bits) {
            offsets[used++] = base + __builtin_ctzll(bits);
            bits &= bits - 1;
        }
        base = offsets[base & 15] + 17;
    }
    for (unsigned i = 0; i < used; ++i)
        for (unsigned j = 0; j < 8; ++j) sum = sum * 31 + ((offsets[i] >> (8 * j)) & 255);
    printf("%llu\n", (unsigned long long)sum);
}
