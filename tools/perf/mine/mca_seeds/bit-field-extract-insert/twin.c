#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static uint64_t kernel(const uint64_t *xs, uint64_t len, uint64_t n) {
    uint64_t mask = len - 1;
    uint64_t dst = 0x5555555555555555ULL;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t w = xs[i & mask] ^ dst;
        uint64_t f1 = (w >> 7) & 0x3ffULL;
        uint64_t f2 = (w >> 23) & 0xfffULL;
        uint64_t cleared = dst & ~(0xfffULL << 12);
        dst = (cleared | ((f2 ^ f1) << 12)) + f1;
    }
    return dst;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint64_t xs[256];
    for (uint64_t i = 0; i < 256; i++) xs[i] = (i + 11) * 0x517cc1b727220a95ULL;
    printf("%llu\n", (unsigned long long)kernel(xs, 256, n));
}
