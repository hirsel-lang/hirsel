#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>

struct node { uint64_t input, no, yes; };

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), x = 0x42444431, sum = 0;
    const struct node want = {13, 1, 0};
    struct node keys[64];
    for (uint64_t j = 0; j < 64; ++j) keys[j] = (struct node){j & 15, j >> 4 & 1, j >> 5};
    for (uint64_t i = 0; i < n; ++i) {
        uint64_t slot = x >> 58;
        while (keys[slot].input != want.input || keys[slot].no != want.no || keys[slot].yes != want.yes)
            slot = (slot + 1) & 63;
        x = x * UINT64_C(0x9e3779b97f4a7c15) + slot;
    }
    for (unsigned j = 0; j < 8; ++j) sum = sum * 31 + ((x >> (j * 8)) & 255);
    printf("%" PRIu64 "\n", sum);
}
