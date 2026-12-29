#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static uint64_t kernel(const uint64_t *xs, uint64_t len, uint64_t reps) {
    if (len < 3) return 0;
    uint64_t acc = 0;
    for (uint64_t r = 0; r < reps; r++) {
        for (uint64_t i = 1; i + 1 < len; i++) {
            acc += xs[i - 1] + xs[i] * 2ULL + xs[i + 1];
        }
    }
    return acc;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint64_t xs[512];
    for (uint64_t i = 0; i < 512; i++) xs[i] = (i + 3) * 13ULL;
    printf("%llu\n", (unsigned long long)kernel(xs, 512, n));
}
