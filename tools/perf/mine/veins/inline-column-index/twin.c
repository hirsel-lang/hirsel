#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
typedef struct { uint32_t ids[4]; } Row;

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    Row rows[16];
    for (uint32_t i = 0; i < 16; i++) {
        uint32_t v = 4 * i;
        rows[i] = (Row){{v + 1, v + 2, v + 3, v + 4}};
    }
    uint32_t state[4] = {3, 5, 7, 11};
    for (uint64_t i = 0; i < n; i++) {
        uint32_t j = i & 3;
        uint32_t x = state[j];
        uint32_t id = rows[(i >> 2) & 15].ids[x & 3];
        state[j] = x * 31 + id;
    }
    uint64_t sum = 0;
    for (uint32_t j = 0; j < 4; j++)
        for (uint32_t shift = 0; shift < 4; shift++)
            sum = sum * 31 + ((state[j] >> (8 * shift)) & 255);
    printf("%llu\n", (unsigned long long)sum);
}
