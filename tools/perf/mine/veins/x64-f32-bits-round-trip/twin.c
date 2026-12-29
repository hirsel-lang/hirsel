#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint32_t words[256], floats[256] = {0}, state = 1763;
    for (uint32_t i = 0; i < 256; ++i) words[i] = (i + 1) * 1664525u & 0x3fffffff;
    for (uint64_t i = 0; i < n; ++i) {
        uint32_t word = words[state >> 24], kept = word;
        float value;
        memcpy(&value, &word, sizeof value);
        if (value != value) kept = 0x7fc00000;
        floats[i & 255] = kept;
        state = state * 1103515245u + word;
    }
    uint64_t sum = state;
    for (uint64_t i = 0; i < 1024; ++i) sum = sum * 31 + (floats[i / 4] >> i % 4 * 8 & 255);
    printf("%" PRIu64 "\n", sum);
}
