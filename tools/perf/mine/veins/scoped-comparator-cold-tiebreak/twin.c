#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { uint64_t a; uint64_t b; } Row;

static inline int cmp_row(const uint8_t *d, Row x, Row y) {
    if (x.a != y.a) return x.a < y.a ? -1 : 1;
    return memcmp(d + x.b, d + y.b, 8);
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10), acc = 0;
    const uint8_t *d = (const uint8_t *)"0123456789abcdef0123456789ABCDEFfedcba9876543210";
    Row rs[32];
    for (uint64_t r = 0; r < n; r++) {
        for (uint64_t k = 0; k < 32; k++)
            rs[k] = (Row){ ((k * 17 + r * 13) & 15) * 256 + (r & 7), ((k + r) & 3) * 8 };
        for (uint64_t i = 1; i < 32; i++) {
            uint64_t j = i;
            while (j > 0 && cmp_row(d, rs[j], rs[j - 1]) < 0) {
                Row t = rs[j]; rs[j] = rs[j - 1]; rs[j - 1] = t;
                j--;
            }
        }
        acc = acc * 31 + (rs[0].a ^ rs[31].b);
    }
    printf("%llu\n", (unsigned long long)acc);
}
