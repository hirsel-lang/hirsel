#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline))
static uint64_t kernel(const uint64_t *xs, uint64_t n, uint64_t key) {
    for (uint64_t i = 0; i < n; i++) {
        if (xs[i] == key) {
            return i;
        }
    }
    return n;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint64_t xs[256];
    for (uint64_t i = 0; i < 256; i++) {
        xs[i] = (i + 1ULL) * 0x9e3779b97f4a7c15ULL;
    }
    uint64_t sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t key = xs[(i * 13ULL) & 255ULL];
        sum += kernel(xs, 256, key);
    }
    printf("%llu\n", (unsigned long long)sum);
    return 0;
}
