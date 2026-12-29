#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>

static uint32_t ascii_lower(uint32_t c) {
    return c >= 'A' && c <= 'Z' ? c + 32 : c;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), hash = 1234567;
    for (uint64_t i = 0; i < n; ++i) {
        uint32_t c = (hash >> 24) & 127;
        uint32_t lower = ascii_lower(c);
        hash = (hash ^ lower) * 1000003;
    }
    printf("%" PRIu64 "\n", hash);
}
