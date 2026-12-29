#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    float x[256], y[64] = {0};
    for (unsigned i = 0; i < 256; i++)
        x[i] = ((i * 13 + 19) % 257) * 0.03125f;
    for (unsigned j = 0; j < 64; j++) y[j] = j * 0.125f;
    for (uint64_t i = 0; i < n; i++) {
        unsigned start = (i % 4) * 64;
        for (unsigned j = 0; j < 64; j++)
            y[j] += x[start + j];
    }
    uint32_t sum = 0;
    for (unsigned i = 0; i < 64; i++) {
        uint32_t word;
        memcpy(&word, &y[i], 4);
        for (unsigned j = 0; j < 4; j++)
            sum = sum * 31 + ((word >> (j * 8)) & 255);
    }
    printf("%u\n", sum);
}
