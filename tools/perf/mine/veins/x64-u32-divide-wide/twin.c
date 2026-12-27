#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    uint32_t range = 0x9E3779B9;
    for (uint64_t i = 0; i < n; i++) {
        uint32_t top = i & 255;
        uint32_t scale = range / (top + 1);
        range = scale * 0x9E3779B1 + top;
        sum = sum * 31 + scale;
    }
    printf("%lu %u\n", (unsigned long)sum, range);
}
