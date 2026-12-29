#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static uint64_t kernel(const uint64_t *a, const uint64_t *b, uint64_t *dst, uint64_t len, uint64_t k, uint64_t reps) {
    for (uint64_t r = 0; r < reps; r++) {
        for (uint64_t i = 0; i < len; i++) {
            dst[i] = a[i] * k + b[i];
        }
    }
    uint64_t sum = 0;
    for (uint64_t i = 0; i < len; i++) sum += dst[i];
    return sum;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint64_t a[512], b[512], dst[512];
    for (uint64_t i = 0; i < 512; i++) {
        a[i] = i * 3ULL + 1ULL;
        b[i] = i * 5ULL + 7ULL;
        dst[i] = 0;
    }
    printf("%llu\n", (unsigned long long)kernel(a, b, dst, 512, 11ULL, n));
}
