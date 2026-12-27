#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), table[64], sum = 0;
    for (uint64_t i = 0; i < 64; i++) table[i] = i * i + 7;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t bits = i * 0x9e3779b97f4a7c15ULL | 1ULL << 63;
        sum = sum * 31 + table[__builtin_ctzll(bits)] * bits * bits;
    }
    printf("%llu\n", (unsigned long long)sum);
}
