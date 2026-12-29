#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    uint32_t state = 0x12345678u;
    for (uint64_t i = 0; i < n; i++) {
        uint32_t m = (state >> 1u) ^ (uint32_t)i;
        uint32_t inv = ~m;
        uint32_t run = inv == 0 ? 32u : (uint32_t)__builtin_ctz(inv);
        sum = sum * 31u + run;
        state = state * 1664525u + 1013904223u;
    }
    printf("%lu\n", (unsigned long)sum);
}
