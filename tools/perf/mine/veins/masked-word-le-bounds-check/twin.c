#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
__attribute__((noinline)) uint64_t probe(const uint8_t *b, uint64_t len, uint64_t n) {
    if (len < 16384) return 0;
    uint64_t sum = 0, h = 0x123456789abcdef1ULL;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t base = (h & 511) << 3, idx = (h >> 9) & 7;
        for (uint64_t k = 0; k < 8; k++) {
            uint64_t slot = (base | (idx & 7)) << 2;
            if (len < 4 || slot > len - 4) abort();
            uint32_t v; memcpy(&v, b + slot, 4);
            sum = sum * 31 + (uint64_t)v;
            idx++;
        }
        h = (h ^ sum) * 0x9e3779b97f4a7c15ULL + 1;
    }
    return sum;
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint8_t *b = calloc(16384, 1);
    for (uint64_t i = 0; i < 4096; i++) {
        uint32_t v = (uint32_t)((i + 1) * 2654435761ULL); memcpy(b + (i << 2), &v, 4);
    }
    printf("%llu\n", (unsigned long long)probe(b, 16384, n));
    free(b); return 0;
}
