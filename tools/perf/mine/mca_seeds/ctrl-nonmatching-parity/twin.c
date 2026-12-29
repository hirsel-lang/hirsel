#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10);
    uint64_t acc = 0x123456789abcdef0ULL;
    for (uint64_t r = 0; r < n; ++r) {
        for (uint64_t j = 0; j < 256; ++j) {
            uint64_t z0 = acc + 0x9e3779b97f4a7c15ULL;
            uint64_t z1 = (z0 ^ (z0 >> 30)) * 0xbf58476d1ce4e5b9ULL;
            uint64_t z2 = (z1 ^ (z1 >> 27)) * 0x94d049bb133111ebULL;
            acc = (z2 ^ (z2 >> 31)) + j;
        }
    }
    printf("%lu\n", (unsigned long)acc);
    return 0;
}
