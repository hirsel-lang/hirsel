#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    static const uint8_t z[16] = {0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5};
    uint64_t x = 17;
    for (uint64_t i = 0; i < n; i++) x += z[(x ^ i) & 15];
    printf("%lu\n", (unsigned long)x);
}
