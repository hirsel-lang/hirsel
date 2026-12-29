#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static uint64_t kernel(const int16_t *xs, uint64_t len, uint64_t reps) {
    uint8_t acc[16] = {0};
    for (uint64_t r = 0; r < reps; r++) {
        for (uint64_t i = 0; i < len; i += 16) {
            for (int k = 0; k < 16; k++) {
                int16_t v = xs[i + k];
                uint8_t clamped = v < 0 ? 0 : (v > 255 ? 255 : (uint8_t)v);
                acc[k] = (uint8_t)(acc[k] + clamped);
            }
        }
    }
    uint64_t sum = 0;
    for (int k = 0; k < 16; k++) sum = sum * 31ULL + acc[k];
    return sum;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    int16_t xs[512];
    for (uint64_t i = 0; i < 512; i++) xs[i] = (int16_t)((i * 19ULL) % 400ULL) - 50;
    printf("%llu\n", (unsigned long long)kernel(xs, 512, n));
}
