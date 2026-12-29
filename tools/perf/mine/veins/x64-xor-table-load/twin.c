#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static __attribute__((noipa)) uint32_t fold_u32(const uint32_t *tbl, uint64_t word, uint64_t n) {
    uint32_t crc = 0x12345678u;
    uint64_t w = word;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t a = w ^ (uint64_t)crc;
        crc = tbl[(a >> 24) & 255]
            ^ tbl[256 + ((a >> 16) & 255)]
            ^ tbl[512 + ((a >> 8) & 255)]
            ^ tbl[768 + (a & 255)];
        w += 0x9e3779b97f4a7c15ULL;
    }
    return crc;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint32_t tbl[1024];
    for (uint64_t i = 0; i < 1024; i++) {
        tbl[i] = (uint32_t)((i + 1) * 0x04c11db7ULL);
    }
    printf("%u\n", fold_u32(tbl, 0x4f474753a5a55a5aULL, n));
    return 0;
}
