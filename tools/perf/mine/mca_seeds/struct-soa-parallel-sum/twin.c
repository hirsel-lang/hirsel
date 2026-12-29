#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static uint64_t kernel(const uint32_t *weights, const uint32_t *scores, uint64_t len, uint64_t reps) {
    uint64_t sum = 0;
    for (uint64_t r = 0; r < reps; r++) {
        for (uint64_t i = 0; i < len; i++) {
            sum += (uint64_t)weights[i] * (uint64_t)scores[i];
        }
    }
    return sum;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint32_t weights[256], scores[256];
    for (uint64_t i = 0; i < 256; i++) {
        weights[i] = (uint32_t)(i * 3 + 1);
        scores[i] = (uint32_t)(i * 7 + 5);
    }
    printf("%llu\n", (unsigned long long)kernel(weights, scores, 256, n));
}
