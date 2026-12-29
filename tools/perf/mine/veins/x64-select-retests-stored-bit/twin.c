#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>

static uint64_t walk(uint64_t n) {
    uint64_t at = n, way = 0;
    for (uint64_t i = 0; i < n; ++i) {
        uint64_t node = at ^ (at >> 7);
        way = (way << 1) | (at > node);
        at = at * 5 + (at > node ? node >> 32 : node);
    }
    return at ^ way;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    printf("%" PRIu64 "\n", walk(strtoull(argv[1], NULL, 10)));
}
