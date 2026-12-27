#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint32_t x = 17;
    for (uint64_t i = 0; i < n; i++) {
        uint32_t j = (uint32_t)i, v = x ^ j, c = j & 31;
        x = (v << c) | (v >> (-c & 31));
    }
    printf("%u\n", x);
}
