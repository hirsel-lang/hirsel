#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10), hash = 1;
    for (uint64_t i = 0; i < n; ++i) {
        uint64_t pending = i * 0x9e3779b97f4a7c15ULL & 0x1111111111111111ULL, seen = 0;
        while (pending != 0) {
            uint64_t id = __builtin_ctzll(pending);
            pending &= pending - 1;
            seen |= 1ULL << id;
        }
        hash = hash * 31 ^ seen;
    }
    printf("%lu\n", hash);
}
