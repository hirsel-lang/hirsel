#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), h = n;
    for (uint64_t k = 0; k < n; k++) {
        volatile uint64_t *x = aligned_alloc(64, 512 * sizeof(uint64_t));
        if (!x) abort();
        x[0] = k ^ h;
        x[1] = h >> 7;
        h = h * 31 + x[k & 1];
        free((void *)x);
    }
    printf("%llu\n", (unsigned long long)h);
}
