#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint32_t x = 7;
    uint64_t bits = 0x924930a5b74c8d31ull;
    for (uint64_t i = 0; i < n; i++) {
        x += (uint32_t)i;
        while (!(bits & (1ull << (x & 63)))) x++;
    }
    uint32_t sum = 0;
    for (unsigned j = 0; j < 4; j++) sum = sum * 31 + ((x >> (8 * j)) & 255);
    printf("%u\n", sum);
}
