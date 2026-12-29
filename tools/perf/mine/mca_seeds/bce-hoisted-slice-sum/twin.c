#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static uint64_t kernel(const uint64_t *xs, uint64_t len, uint64_t reps) {
    uint64_t acc = 0;
    for (uint64_t r = 0; r < reps; r++) {
        for (uint64_t i = 0; i < len; i++) {
            acc += xs[i];
        }
    }
    return acc;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint64_t xs[512];
    for (uint64_t i = 0; i < 512; i++) xs[i] = (i + 1) * 17ULL;
    printf("%llu\n", (unsigned long long)kernel(xs, 512, n));
}
