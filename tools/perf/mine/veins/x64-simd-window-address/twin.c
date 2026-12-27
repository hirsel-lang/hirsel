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
    Four lo = {1,2,3,4}, hi = {5,6,7,8};
    for (uint64_t i = 0; i < n; i++) {
        for (uint64_t k = 0; k < 4; k++) {
            const uint32_t *p = x + (i & 15) + 8*k;
            lo += load(p) + load(p + 1) + load(p + 2);
            hi += load(p + 4) + load(p + 5) + load(p + 6);
        }
    }
    uint8_t lanes[32];
    memcpy(lanes, &lo, 16);
    memcpy(lanes + 16, &hi, 16);
    uint64_t sum = 0;
    for (int i = 0; i < 32; i++) sum = sum * 31 + lanes[i];
    printf("%lu\n", (unsigned long)sum);
}
