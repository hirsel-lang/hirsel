#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static int holds(const uint64_t *words, uint64_t len, uint64_t x) {
    uint64_t at = x >> 6;
    if (at >= len) return 0;
    return words[at] >> (x & 63) & 1;
}

int main(int argc, char **argv) {
    if (argc < 2) return 1;
    uint64_t n = strtoull(argv[1], NULL, 10), len = 15;
    uint64_t *words = malloc(len * sizeof(*words));
    if (!words) return 1;
    for (uint64_t i = 0; i < len; ++i) words[i] = (i + 1) * 0x9e3779b97f4a7c15u;
    uint64_t x = 1, sum = 0;
    for (uint64_t i = 0; i < n; ++i) {
        x = x * 6364136223846793005u + 1442695040888963407u;
        sum += holds(words, len, x >> 54);
    }
    printf("%" PRIu64 "\n", sum);
    free(words);
}
