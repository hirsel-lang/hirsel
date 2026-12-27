#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0, seed = 0x572a6b1f03d49c8eULL;
    enum op { Union, Intersection, Difference, Xor };
    for (enum op op = Union; op <= Xor; ++op) {
        uint64_t x = seed;
        for (uint64_t i = 0; i < n; ++i) {
            uint64_t y = seed ^ i, v;
            switch (op) {
            case Union: v = x | y; break;
            case Intersection: v = x & y; break;
            case Difference: v = x & ~y; break;
            case Xor: v = x ^ y; break;
            }
            x = ((v << 7) | (v >> 57)) ^ i;
        }
        for (unsigned j = 0; j < 8; ++j)
            sum = sum * 31 + ((x >> (j * 8)) & 255);
        seed = (seed << 13) | (seed >> 51);
    }
    printf("%lu\n", sum);
}
