#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint32_t depth[65], x = 271;
    for (unsigned i = 0; i < 64; i++) depth[i] = i;
    for (uint64_t i = 0; i < n; i++) {
        uint32_t j = i & 63;
        if (depth[j] == UINT32_MAX) {
            depth[j] = x;
            x += (uint32_t)i;
        } else {
            x = (x ^ depth[j]) + 17;
            depth[j] = UINT32_MAX;
        }
    }
    depth[64] = x;
    uint32_t sum = 0;
    for (unsigned i = 0; i < 65; i++)
        for (unsigned j = 0; j < 4; j++) sum = sum * 31 + ((depth[i] >> (8 * j)) & 255);
    printf("%u\n", sum);
}
