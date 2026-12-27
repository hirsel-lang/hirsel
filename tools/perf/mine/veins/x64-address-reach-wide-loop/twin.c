#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), raw[512];
    for (uint64_t i = 0; i < 512; i++) raw[i] = (i * 13 + 7) % 32;
    uint64_t row = 1, hash = 17, k0 = 1, k1 = 3, k2 = 5, k3 = 7;
    for (uint64_t round = 0; round < n; round++) {
        uint64_t pos = 0, matched = 0, terminal = 0;
        while (row < 192 && pos < 128) {
            uint64_t edge = raw[row + raw[raw[128 + pos]]];
            if (edge < 192) row = edge;
            else { uint64_t after = edge ^ 0x80000000; if (after >= 192 || after == 0) { terminal = after == 0; break; } matched = pos; row = after; }
            pos++;
        }
        k0 ^= row; k1 += k0; k2 ^= k1; k3 += k2;
        hash = hash * 31 + row + matched + k3 + terminal; row = 1;
    }
    printf("%lu\n", (unsigned long)hash);
}
