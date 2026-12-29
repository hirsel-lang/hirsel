#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static uint64_t kernel(const uint64_t *xs, uint64_t len, uint64_t n) {
    uint64_t mask = len - 1;
    uint64_t acc = 1;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t v = xs[i & mask] ^ acc;
        uint64_t out;
        if ((v & 31ULL) == 0) {
            out = v + 1ULL;
        } else {
            uint64_t a = v * 3ULL + 1ULL;
            if ((a & 63ULL) == 7ULL) out = a;
            else out = a ^ (a >> 4);
        }
        acc += out;
    }
    return acc;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint64_t xs[256];
    for (uint64_t i = 0; i < 256; i++) xs[i] = i * 41ULL + 3ULL;
    printf("%llu\n", (unsigned long long)kernel(xs, 256, n));
}
