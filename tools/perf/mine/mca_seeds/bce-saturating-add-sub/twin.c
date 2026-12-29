#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static uint64_t kernel(const uint32_t *a, const uint32_t *b, uint64_t len, uint64_t reps) {
    uint64_t acc = 0;
    for (uint64_t r = 0; r < reps; r++) {
        for (uint64_t i = 0; i < len; i++) {
            uint32_t s = a[i] + b[i];
            if (s < a[i]) s = UINT32_MAX;
            uint32_t d = s > 0x40000000u ? (s - 0x40000000u) : 0u;
            acc += (uint64_t)d;
        }
    }
    return acc;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint32_t a[512], b[512];
    for (uint64_t i = 0; i < 512; i++) {
        a[i] = (uint32_t)(i + 1) * 0x01010101u;
        b[i] = (uint32_t)(i + 7) * 0x02030507u;
    }
    printf("%llu\n", (unsigned long long)kernel(a, b, 512, n));
}
