#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint32_t a = 0x12345678U, b = 0x9abcdef0U;
    for (uint64_t i = 0; i < n; ++i) {
        uint32_t step = (uint32_t)i;
        a = __builtin_bswap32(a) + (step ^ b);
        b = __builtin_bswap32(b) + (a ^ 0x9e3779b9U);
    }
    uint64_t out_val = ((uint64_t)a << 32) | (uint64_t)b;
    printf("%llu\n", (unsigned long long)out_val);
}
