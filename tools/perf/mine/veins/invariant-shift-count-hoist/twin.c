#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

__attribute__((noinline)) uint64_t scan(
    const uint8_t *d, uint64_t dlen, uint32_t *t, uint64_t tlen, uint64_t n, uint64_t sh, uint64_t mm) {
    if (dlen < 4096 || tlen < 4096) return 0;
    uint64_t pos = 0, sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        if (pos > dlen - 8 || mm > 8 || (8 - mm) * 8 >= 64 || sh >= 64) abort();
        uint64_t w; memcpy(&w, d + pos, 8);
        uint64_t h = (((w << ((8 - mm) * 8)) * 0x1e35a7bdULL) >> sh) & 4095;
        uint64_t prev = t[h];
        t[h] = (uint32_t)pos;
        sum = sum * 31 + (prev ^ pos);
        pos = (pos + 1 + (h & 3)) & 4079;
    }
    return sum;
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint8_t d[4096]; for (uint64_t i = 0; i < 4096; i++) d[i] = (uint8_t)(i * 37 + 13);
    uint32_t *t = calloc(4096, sizeof(uint32_t));
    printf("%llu\n", (unsigned long long)scan(d, 4096, t, 4096, n, 52, 6));
    free(t); return 0;
}
