#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static uint64_t sat(uint64_t a, uint64_t b) { return __builtin_add_overflow(a, b, &a) ? UINT64_MAX : a; }
static uint64_t read_le(const uint8_t *b, size_t at, size_t width) {
    if (at + width > 320) abort();
    uint64_t x = 0; memcpy(&x, b + at, width); return x;
}
int main(int argc, char **argv) {
    uint8_t b[320] = {0}; uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    for (uint32_t i = 0; i < 32; i++) {
        uint16_t at = i * 8; uint32_t cell = at + 2 + (i & 1), w = i * 98761;
        memcpy(b + 256 + i * 2, &at, 2);
        b[at] = i & 1; b[cell] = (i >> 1) & 1;
        memcpy(b + cell + 1, &w, 4);
    }
    for (uint64_t i = 0; i < n; i++) {
        b[(i & 31) * 8 + 4] = sum;
        uint64_t rows = 0, charge = 0;
        for (unsigned j = 0; j < 32; j++) {
            uint64_t at = read_le(b, 256 + 2*j, 2), key = read_le(b, at, 2), cell = at + 2 + key;
            uint64_t w = read_le(b, cell, 1) == 0 ? read_le(b, cell + 1, 2) : read_le(b, cell + 1, 4);
            uint64_t cost = 62 + ((key + (i & 15) + 7) / 8) * 8 + ((w + 7) / 8) * 8;
            rows = sat(rows, 1); charge = sat(charge, cost);
        }
        sum = sum * 31 + rows * 31 + charge;
    }
    printf("%llu\n", (unsigned long long)sum);
}
