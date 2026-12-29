#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef uint32_t packet __attribute__((vector_size(16)));

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    packet x = {7, 344, 5063, 81234}, bias = {11, 523, 3147, 11639};
    for (uint64_t i = 0; i < n; ++i) {
        packet y = __builtin_shufflevector(x, x, 1, 0, 3, 2);
        packet z = __builtin_shufflevector(y + x, y - x, 0, 5, 2, 7);
        x = z ^ ((z >> 11) ^ bias);
    }
    uint64_t total = 0;
    for (int k = 0; k < 4; ++k)
        for (int j = 0; j < 4; ++j)
            total = total * 31 + ((x[k] >> (8 * j)) & 255);
    printf("%llu\n", (unsigned long long)total);
}
