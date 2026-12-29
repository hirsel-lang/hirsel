#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static uint64_t reverse_bits(uint64_t x) {
    const uint64_t pairs = 0x5555555555555555, quarters = 0x3333333333333333;
    const uint64_t halves = 0x0f0f0f0f0f0f0f0f;
    uint64_t y = ((x & pairs) << 1) | ((x >> 1) & pairs);
    uint64_t z = ((y & quarters) << 2) | ((y >> 2) & quarters);
    return __builtin_bswap64(((z & halves) << 4) | ((z >> 4) & halves));
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), x = 0x7ef4c60a3519db28;
    for (uint64_t i = 0; i < n; i++)
        x = __builtin_bswap64(reverse_bits(x)) + i;
    printf("%lu\n", (unsigned long)x);
}
