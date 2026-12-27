#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint32_t x = 7;
    for (uint64_t i = 0; i < n; i++) {
        uint32_t y = x * 0x9e3779b1u;
        x = (x ^ (uint32_t)i) + (y & 65535);
    }
    uint32_t sum = 0;
    for (unsigned j = 0; j < 4; j++) sum = sum * 31 + ((x >> (8 * j)) & 255);
    printf("%u\n", sum);
}
