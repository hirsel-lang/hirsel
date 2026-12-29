#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), x = n;
    for (uint64_t i = 0; i < n; ++i)
        x = ((x << 13) | (x >> 51)) + i * sizeof(uint8_t);
    printf("%" PRIu64 "\n", x);
}
