#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>

struct option { uint64_t some, value; };
struct comparator { struct option minor, patch; };
static int compatible(const struct comparator *c, uint64_t minor, uint64_t patch) {
    return c->minor.some == 1 && c->minor.value == minor && c->patch.some == 1 && c->patch.value == patch;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), x = 0x53454d56, sum = 0;
    struct comparator bounds[8] = {0};
    for (unsigned j = 1; j < 8; j++) bounds[j] = (struct comparator){{1, j & 1}, {1, j >> 1}};
    for (uint64_t i = 0; i < n; ++i) {
        uint64_t bit = compatible(&bounds[x >> 61], (x >> 24) & 7, (x >> 16) & 15);
        x = x * UINT64_C(0x9e3779b97f4a7c15) + bit;
    }
    for (unsigned j = 0; j < 8; ++j) sum = sum * 31 + ((x >> (j * 8)) & 255);
    printf("%" PRIu64 "\n", sum);
}
