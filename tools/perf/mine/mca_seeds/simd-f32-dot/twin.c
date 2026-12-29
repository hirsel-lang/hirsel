#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

__attribute__((noinline)) static uint32_t kernel(const float *a, const float *b, uint64_t len, uint64_t reps) {
    float acc0 = 0.0f, acc1 = 0.0f, acc2 = 0.0f, acc3 = 0.0f;
    for (uint64_t r = 0; r < reps; r++) {
        for (uint64_t i = 0; i < len; i += 4) {
            acc0 += a[i] * b[i];
            acc1 += a[i + 1] * b[i + 1];
            acc2 += a[i + 2] * b[i + 2];
            acc3 += a[i + 3] * b[i + 3];
        }
    }
    float total = (acc0 + acc1) + (acc2 + acc3);
    uint32_t bits;
    memcpy(&bits, &total, sizeof bits);
    return bits;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    float a[512], b[512];
    for (uint64_t i = 0; i < 512; i++) {
        a[i] = (float)(i & 15u) * 0.25f;
        b[i] = (float)((i + 3u) & 15u) * 0.125f;
    }
    printf("%u\n", kernel(a, b, 512, n));
}
