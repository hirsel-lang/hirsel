#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint64_t x = 0x76543210fedcba98ULL;
    for (uint64_t i = 0; i < n; ++i) {
        x = (x ^ i) * 0x9e3779b97f4a7c15ULL;
    }
    uint64_t sum = 0;
    for (unsigned j = 0; j < 8; ++j)
        sum = sum * 31 + ((x >> (j * 8)) & 255);
    printf("%llu\n", (unsigned long long)sum);
}
