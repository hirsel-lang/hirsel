#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef uint32_t Four __attribute__((vector_size(16)));
static Four load(const uint32_t *x) {
    Four v;
    memcpy(&v, x, sizeof v);
    return v;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint32_t x[64];
    for (uint64_t i = 0; i < 64; i++) x[i] = i;
    Four lo = {0}, hi = {0};
    for (uint64_t i = 0; i < n; i++) {
        for (uint64_t k = 0; k < 4; k++) {
            const uint32_t *p = x + (i & 15) + 8*k;
            lo += load(p) + load(p + 1) + load(p + 2);
            hi += load(p + 4) + load(p + 5) + load(p + 6);
        }
    }
    Four v = lo ^ hi;
    printf("%u\n", v[0] ^ v[1] ^ v[2] ^ v[3]);
}
