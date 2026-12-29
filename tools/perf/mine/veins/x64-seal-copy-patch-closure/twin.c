#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static uint16_t word(const uint8_t *p) { return p[0] | (uint16_t)p[1] << 8; }
static void seal(uint8_t *dst, const uint8_t *src, size_t len, uint64_t k) {
    size_t at = 0;
    for (unsigned i = 0; i < 3; i++) {
        size_t p = word(src + len - 6 + 2 * i);
        if (p + 2 > len || !word(src + p)) abort();
        uint16_t size = word(src + p) - 1;
        size_t cell = p + 3 + size, dest = at + 2 + size;
        if (cell + 3 > len || dest + 3 > 21) abort();
        memcpy(dst + at, &size, 2);
        memcpy(dst + at + 2, src + p + 3, size);
        memcpy(dst + dest, src + cell, 3);
        dst[dest + 1] = dest ^ k;
        at = dest + 3;
    }
}
int main(int argc, char **argv) {
    uint8_t b[30] = "\002\0apX-Y\003\0abcU-V\004\0axyzK-L\007\0\017\0\0\0", dst[21] = {0};
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        seal(dst, b, sizeof b, i);
        b[3] = dst[17] + dst[5];
    }
    for (size_t i = 0; i < sizeof dst; i++) sum = sum * 31 + dst[i];
    printf("%llu\n", (unsigned long long)sum);
}
